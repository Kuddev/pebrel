import XCTest
@testable import Pebrel

final class NativeTests: XCTestCase {
    func testTerminalCellsKeepColorAndGraphemes() throws {
        let grid = try XCTUnwrap(TerminalGrid())
        XCTAssertNotNil(grid.feed(Data("\u{1b}[38;2;21;67;89m中e\u{301}\u{1b}[0m".utf8)))
        XCTAssertTrue(grid.snapshot().contains(0))
        let row = grid.rows[0]
        XCTAssertEqual(row.string(at: row.cells[0]), "中")
        XCTAssertEqual(row.cells[0].foreground, 0x154359)
        XCTAssertEqual(row.cells[0].width, 2)
        XCTAssertEqual(row.cells[1].width, 0)
        XCTAssertEqual(row.string(at: row.cells[2]), "e\u{301}")
    }

    func testKeyAndPasteEncoders() throws {
        let grid = try XCTUnwrap(TerminalGrid())
        let ctrlC = grid.encodeKey(hid: 0x06, mods: 2, text: "\u{03}", unshifted: 0x63)
        XCTAssertEqual(ctrlC, Data([0x03]))
        let esc = grid.encodeKey(hid: 0x29, mods: 0, text: "UIKeyInputEscape")
        XCTAssertEqual(esc, Data([0x1B]))
        let pasted = grid.encodePaste("ls -la")
        XCTAssertTrue(String(decoding: pasted, as: UTF8.self).contains("ls -la"))

        // Verify background snapshot accumulation preserves dirty rows for the canvas.
        XCTAssertNotNil(grid.feed(Data("hello\r\n".utf8)))
        XCTAssertTrue(grid.snapshot(accumulateForCanvas: true).contains(0))
        XCTAssertTrue(grid.snapshot(accumulateForCanvas: false).contains(0))

        // Verify pebrel_vt_wheel emits arrow/mouse bytes on alternate screen (tmux/vim).
        XCTAssertNotNil(grid.feed(Data("\u{1b}[?1049h".utf8)))
        let wheelUp = grid.wheel(lines: -1, cellX: 1, cellY: 1)
        XCTAssertFalse(wheelUp.isEmpty)
    }

    func testCreateAndCloseSSHSession() {
        var id: Int64 = 0
        let empty = PebrelBytes(data: nil, len: 0)
        let error = pebrel_ssh_create("127.0.0.1", 1, "test", empty, "", empty, &id)
        defer { pebrel_string_free(error) }
        XCTAssertNil(error)
        XCTAssertGreaterThan(id, 0)
        XCTAssertNil(pebrel_ssh_close(id))
    }
}
