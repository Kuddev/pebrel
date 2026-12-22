import UIKit
import CoreText
import PebrelCore

extension UIColor {
    convenience init(rgb: UInt32) {
        self.init(red: CGFloat((rgb >> 16) & 255) / 255, green: CGFloat((rgb >> 8) & 255) / 255,
                  blue: CGFloat(rgb & 255) / 255, alpha: 1)
    }
}

struct GridRow {
    var cells: [PebrelCell]
    var text: [UInt8]

    func string(at cell: PebrelCell) -> String {
        String(decoding: text[cell.start ..< cell.start + cell.length], as: UTF8.self)
    }
}

final class TerminalGrid {
    let handle: OpaquePointer
    private(set) var frame = PebrelFrame()
    private(set) var rows: [GridRow] = []
    private var pendingDirtyRows = IndexSet()
    private var reply = [UInt8](repeating: 0, count: 65536)

    init?(columns: UInt16 = 48, height: UInt16 = 24, history: UInt16 = 1000) {
        guard let vt = pebrel_vt_new(columns, height, history) else { return nil }
        handle = vt
    }

    deinit { pebrel_vt_free(handle) }

    func apply(_ palette: Palette) {
        let ansi = palette.ansi.map(\.packed)
        _ = pebrel_vt_colors(handle, palette.foreground.packed, palette.background.packed, palette.accent.packed, ansi)
    }

    func feed(_ data: Data) -> Data? {
        let count = reply.count
        let n = data.withUnsafeBytes { bytes in
            pebrel_vt_feed(handle, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count, &reply, count)
        }
        return n >= 0 ? Data(reply.prefix(Int(n))) : nil
    }

    func encodeKey(hid: UInt16, mods: UInt16, text: String = "", unshifted: UInt32 = 0) -> Data {
        var out = [CChar](repeating: 0, count: 256)
        let safeText = ((mods & 6) == 0 && InputValidation.isPrintableKeyText(text)) ? text : ""
        let n = safeText.withCString { cstr in
            pebrel_vt_key(handle, hid, mods, safeText.isEmpty ? nil : cstr, safeText.utf8.count, unshifted, &out, out.count)
        }
        guard n > 0 else { return Data() }
        return Data(out.prefix(Int(n)).map { UInt8(bitPattern: $0) })
    }

    func encodePaste(_ text: String) -> Data {
        var input = Array(text.utf8.map { CChar(bitPattern: $0) })
        var out = [CChar](repeating: 0, count: max(256, input.count * 2 + 32))
        let n = input.withUnsafeMutableBufferPointer { buf in
            pebrel_vt_paste(handle, buf.baseAddress, buf.count, &out, out.count)
        }
        guard n > 0 else { return Data(text.utf8) }
        return Data(out.prefix(Int(n)).map { UInt8(bitPattern: $0) })
    }

    func wheel(lines: Int32, cellX: UInt16, cellY: UInt16) -> Data {
        var out = [CChar](repeating: 0, count: 256)
        let n = pebrel_vt_wheel(handle, lines, cellX, cellY, &out, out.count)
        guard n > 0 else { return Data() }
        return Data(out.prefix(Int(n)).map { UInt8(bitPattern: $0) })
    }

    func scroll(lines: Int32) {
        pebrel_vt_scroll(handle, lines)
    }

    func visiblePlainText() -> String {
        rows.map { row in
            row.cells.map { row.string(at: $0) }.joined().trimmingCharacters(in: .whitespaces)
        }.joined(separator: "\n")
    }

    /// Snapshots dirty rows from PebrelVT and retains them in `pendingDirtyRows`
    /// so background preview updates never cause `TerminalCanvas.refresh()` to miss a redraw.
    @discardableResult
    func snapshot(accumulateForCanvas: Bool = false) -> IndexSet {
        guard pebrel_vt_begin(handle, &frame) else { return [] }
        defer { pebrel_vt_end(handle) }
        let width = Int(frame.columns), height = Int(frame.rows)
        if rows.count != height || rows.first?.cells.count != width {
            rows = Array(repeating: GridRow(cells: Array(repeating: PebrelCell(), count: width),
                                            text: Array(repeating: 0, count: width * 4)), count: height)
        }
        var changed = IndexSet()
        for y in 0..<height {
            var dirty = false
            guard pebrel_vt_next_row(handle, &dirty) else { break }
            guard dirty else { continue }
            var row = rows[y]
            let capacity = row.text.count
            var count = pebrel_vt_row(handle, &row.cells, width, &row.text, capacity)
            if count > capacity {
                row.text = Array(repeating: 0, count: count)
                count = pebrel_vt_row(handle, &row.cells, width, &row.text, count)
            }
            guard count >= 0 else { continue }
            rows[y] = row
            changed.insert(y)
        }
        if accumulateForCanvas {
            pendingDirtyRows.formUnion(changed)
            return changed
        }
        if !pendingDirtyRows.isEmpty {
            changed.formUnion(pendingDirtyRows)
            pendingDirtyRows.removeAll()
        }
        return changed
    }
}

final class TerminalCanvas: UIView, UIKeyInput {
    let grid: TerminalGrid
    var face: UIFont
    var onSendData: ((Data) -> Void)?
    var onResizeGrid: ((UInt16, UInt16, UInt16, UInt16) -> Void)?
    var onFontSizeChange: ((Int) -> Void)?
    var activeModifiers: () -> UInt16 = { 0 }
    var onConsumeModifiers: (() -> Void)?

    var cellWidth: CGFloat { ("M" as NSString).size(withAttributes: [.font: face]).width.rounded(.up) }
    var cellHeight: CGFloat { ceil(face.lineHeight + 2) }
    let inset: CGFloat = 12
    private var dimensions: CGSize = .zero
    private var pinchBaseSize: CGFloat = 14
    private var panAccumulator: CGFloat = 0

    init(grid: TerminalGrid, fontName: String = TerminalFontChoice.jetBrainsMono.rawValue, fontSize: CGFloat = 14) {
        self.grid = grid
        self.face = UIFont(name: fontName, size: fontSize) ?? .monospacedSystemFont(ofSize: fontSize, weight: .regular)
        super.init(frame: .zero)
        isOpaque = true
        contentMode = .redraw
        accessibilityIdentifier = "terminal.grid"
        isAccessibilityElement = true
        setupGestures()
        refresh()
    }

    required init?(coder: NSCoder) { return nil }

    func updateFont(name: String, size: CGFloat) {
        let next = UIFont(name: name, size: size) ?? .monospacedSystemFont(ofSize: size, weight: .regular)
        guard next.fontName != face.fontName || abs(next.pointSize - face.pointSize) > 0.1 else { return }
        face = next
        dimensions = .zero
        setNeedsLayout()
        setNeedsDisplay()
    }

    private func setupGestures() {
        let tap = UITapGestureRecognizer(target: self, action: #selector(handleTap))
        addGestureRecognizer(tap)

        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(handlePinch(_:)))
        addGestureRecognizer(pinch)

        let pan = UIPanGestureRecognizer(target: self, action: #selector(handlePan(_:)))
        addGestureRecognizer(pan)
    }

    @objc private func handleTap() {
        becomeFirstResponder()
    }

    @objc private func handlePinch(_ recognizer: UIPinchGestureRecognizer) {
        switch recognizer.state {
        case .began:
            pinchBaseSize = face.pointSize
        case .changed:
            let next = AppSettings.clampFontSize(Int((pinchBaseSize * recognizer.scale).rounded()))
            if CGFloat(next) != face.pointSize {
                updateFont(name: face.fontName, size: CGFloat(next))
                onFontSizeChange?(next)
            }
        default:
            break
        }
    }

    @objc private func handlePan(_ recognizer: UIPanGestureRecognizer) {
        switch recognizer.state {
        case .began:
            panAccumulator = 0
        case .changed:
            let delta = recognizer.translation(in: self).y
            recognizer.setTranslation(.zero, in: self)
            panAccumulator += delta
            let step = max(12, cellHeight)
            let lines = Int32(panAccumulator / step)
            if lines != 0 {
                panAccumulator -= CGFloat(lines) * step
                let pt = recognizer.location(in: self)
                let cx = UInt16(max(0, min(Int(grid.frame.columns), Int(floor((pt.x - inset) / max(1, cellWidth))))))
                let cy = UInt16(max(0, min(Int(grid.frame.rows), Int(floor((pt.y - inset) / max(1, cellHeight))))))
                // Natural iOS scroll: dragging down (delta > 0) pulls scrollback down (negative lines in pebrel_vt_wheel).
                let encoded = grid.wheel(lines: -lines, cellX: cx, cellY: cy)
                if !encoded.isEmpty {
                    onSendData?(encoded)
                }
                refresh()
            }
        default:
            break
        }
    }

    // MARK: - UIKeyInput & Hardware Keyboard

    override var canBecomeFirstResponder: Bool { true }
    var hasText: Bool { true }
    var autocorrectionType: UITextAutocorrectionType { get { .no } set {} }
    var autocapitalizationType: UITextAutocapitalizationType { get { .none } set {} }
    var smartQuotesType: UITextSmartQuotesType { get { .no } set {} }
    var smartDashesType: UITextSmartDashesType { get { .no } set {} }

    func insertText(_ text: String) {
        let mods = activeModifiers()
        if mods != 0, text.unicodeScalars.count == 1, let scalar = text.unicodeScalars.first,
           let mapping = InputValidation.hidUsage(for: scalar) {
            let finalMods = mods | (mapping.shifted ? 1 : 0)
            let encoded = grid.encodeKey(hid: mapping.hid, mods: finalMods, text: "", unshifted: mapping.unshifted)
            onConsumeModifiers?()
            if !encoded.isEmpty {
                onSendData?(encoded)
                return
            }
        }
        onConsumeModifiers?()
        let normalized = text.replacingOccurrences(of: "\n", with: "\r")
        onSendData?(Data(normalized.utf8))
    }

    func deleteBackward() {
        let encoded = grid.encodeKey(hid: 0x2A, mods: activeModifiers())
        onConsumeModifiers?()
        onSendData?(encoded.isEmpty ? Data([0x7F]) : encoded)
    }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        var handled = false
        for press in presses {
            guard let key = press.key else { continue }
            var mods = activeModifiers()
            if key.modifierFlags.contains(.shift) { mods |= 1 }
            if key.modifierFlags.contains(.control) { mods |= 2 }
            if key.modifierFlags.contains(.alternate) { mods |= 4 }
            if key.modifierFlags.contains(.command) { continue }
            guard let hid = UInt16(exactly: key.keyCode.rawValue) else { continue }
            let rawText = key.characters
            let text = ((mods & 6) == 0 && InputValidation.isPrintableKeyText(rawText)) ? rawText : ""
            let rawUnshifted = key.charactersIgnoringModifiers
            let unshifted: UInt32
            if rawUnshifted.unicodeScalars.count == 1, InputValidation.isPrintableKeyText(rawUnshifted),
               let scalar = rawUnshifted.unicodeScalars.first {
                unshifted = scalar.value
            } else {
                unshifted = 0
            }
            let encoded = grid.encodeKey(hid: hid, mods: mods, text: text, unshifted: unshifted)
            if !encoded.isEmpty {
                onConsumeModifiers?()
                onSendData?(encoded)
                handled = true
            }
        }
        if !handled {
            super.pressesBegan(presses, with: event)
        }
    }

    // MARK: - Layout & Draw

    override func layoutSubviews() {
        super.layoutSubviews()
        let size = CGSize(width: max(1, min(4096, floor((bounds.width - 2 * inset) / cellWidth))),
                          height: max(1, min(4096, floor((bounds.height - 2 * inset) / cellHeight))))
        guard bounds.width > inset * 2, bounds.height > inset * 2, size != dimensions else { return }
        dimensions = size
        let cw = UInt16(ceil(cellWidth)), ch = UInt16(ceil(cellHeight))
        if let onResizeGrid {
            onResizeGrid(UInt16(size.width), UInt16(size.height), cw, ch)
        } else {
            _ = pebrel_vt_resize(grid.handle, UInt16(size.width), UInt16(size.height), cw, ch)
        }
        refresh()
    }

    func refresh() {
        let previous = Int(grid.frame.cursor_y)
        var changed = grid.snapshot()
        changed.insert(previous)
        changed.insert(Int(grid.frame.cursor_y))
        backgroundColor = UIColor(rgb: grid.frame.background)
        for y in changed { setNeedsDisplay(CGRect(x: 0, y: inset + CGFloat(y) * cellHeight, width: bounds.width, height: cellHeight)) }
        if UIAccessibility.isVoiceOverRunning || ProcessInfo.processInfo.arguments.contains("-capture") {
            accessibilityValue = grid.visiblePlainText()
        }
    }

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext() else { return }
        UIColor(rgb: grid.frame.background).setFill()
        ctx.fill(rect)
        let first = max(0, Int(floor((rect.minY - inset) / cellHeight)))
        let end = min(grid.rows.count, Int(ceil((rect.maxY - inset) / cellHeight)))
        guard first < end else { return }
        for y in first..<end {
            let row = grid.rows[y]
            for (x, cell) in row.cells.enumerated() where cell.width > 0 {
                let box = CGRect(x: inset + CGFloat(x) * cellWidth, y: inset + CGFloat(y) * cellHeight,
                                 width: CGFloat(cell.width) * cellWidth, height: cellHeight)
                UIColor(rgb: cell.background).setFill()
                ctx.fill(box)
                if cell.flags & 32 != 0 { continue }
                let string = row.string(at: cell)
                if string == " " && cell.flags & 12 == 0 { continue }
                var traits: UIFontDescriptor.SymbolicTraits = []
                if cell.flags & 1 != 0 { traits.insert(.traitBold) }
                if cell.flags & 2 != 0 { traits.insert(.traitItalic) }
                let font = traits.isEmpty ? face : face.fontDescriptor.withSymbolicTraits(traits).map {
                    UIFont(descriptor: $0, size: face.pointSize)
                } ?? face
                let color = UIColor(rgb: cell.foreground).withAlphaComponent(cell.flags & 16 != 0 ? 0.65 : 1)
                let line = CTLineCreateWithAttributedString(NSAttributedString(string: string,
                    attributes: [.font: font, .foregroundColor: color]))
                ctx.saveGState()
                ctx.translateBy(x: box.minX, y: box.minY + face.ascender + 1)
                ctx.scaleBy(x: 1, y: -1)
                ctx.textMatrix = .identity
                ctx.textPosition = .zero
                CTLineDraw(line, ctx)
                ctx.restoreGState()
                color.setFill()
                if cell.flags & 4 != 0 { ctx.fill(CGRect(x: box.minX, y: box.maxY - 2, width: box.width, height: 1)) }
                if cell.flags & 8 != 0 { ctx.fill(CGRect(x: box.minX, y: box.midY, width: box.width, height: 1)) }
            }
        }
        if grid.frame.cursor_visible {
            let box = CGRect(x: inset + CGFloat(grid.frame.cursor_x) * cellWidth, y: inset + CGFloat(grid.frame.cursor_y) * cellHeight,
                             width: cellWidth, height: cellHeight)
            let color = UIColor(rgb: grid.frame.cursor_color)
            color.setFill()
            switch grid.frame.cursor_style {
            case 0: ctx.fill(CGRect(x: box.minX, y: box.minY, width: 2, height: box.height))
            case 2: ctx.fill(CGRect(x: box.minX, y: box.maxY-2, width: box.width, height: 2))
            case 3: color.setStroke(); ctx.stroke(box.insetBy(dx: 0.5, dy: 0.5))
            default: color.withAlphaComponent(0.55).setFill(); ctx.fill(box)
            }
        }
    }
}
