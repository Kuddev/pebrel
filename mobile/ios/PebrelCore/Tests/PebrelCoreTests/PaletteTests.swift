import XCTest
@testable import PebrelCore

final class PaletteTests: XCTestCase {
    private let sampleJSON = """
    {
      "MintLight": {
        "shell": [234, 242, 238],
        "background": [248, 252, 249],
        "foreground": [38, 60, 51],
        "muted": [88, 115, 101],
        "accent": [40, 116, 94],
        "selected": [220, 235, 226],
        "line": [208, 224, 214],
        "red": [163, 66, 72],
        "green": [40, 116, 94],
        "yellow": [136, 98, 31],
        "ansi": [[0,0,0],[1,1,1],[2,2,2],[3,3,3],[4,4,4],[5,5,5],[6,6,6],[7,7,7],[8,8,8],[9,9,9],[10,10,10],[11,11,11],[12,12,12],[13,13,13],[14,14,14],[15,15,15]]
      },
      "MintDark": {
        "shell": [14, 20, 18],
        "background": [20, 28, 25],
        "foreground": [226, 238, 233],
        "muted": [140, 165, 155],
        "accent": [80, 190, 156],
        "selected": [34, 52, 46],
        "line": [45, 65, 58],
        "red": [220, 100, 104],
        "ansi": [[0,0,0],[1,1,1],[2,2,2],[3,3,3],[4,4,4],[5,5,5],[6,6,6],[7,7,7],[8,8,8],[9,9,9],[10,10,10],[11,11,11],[12,12,12],[13,13,13],[14,14,14],[15,15,15]]
      }
    }
    """

    func testLoadsAndResolvesSystemTheme() throws {
        let catalog = ThemeCatalog(palettes: try Palette.load(Data(sampleJSON.utf8)))
        XCTAssertEqual(catalog.orderedNames, ["MintLight", "MintDark"])
        let light = catalog.resolve(themeName: "MintDark", followSystem: true, systemIsDark: false)
        XCTAssertEqual(light.name, "MintLight")
        XCTAssertFalse(light.palette.isDark)
        let dark = catalog.resolve(themeName: "MintLight", followSystem: true, systemIsDark: true)
        XCTAssertEqual(dark.name, "MintDark")
        XCTAssertTrue(dark.palette.isDark)
        let manual = catalog.resolve(themeName: "MintDark", followSystem: false, systemIsDark: false)
        XCTAssertEqual(manual.name, "MintDark")
        let missing = catalog.resolve(themeName: "UnknownTheme", followSystem: false, systemIsDark: false)
        XCTAssertEqual(missing.name, "MintLight")
    }

    func testRejectsMissingDefaultOrShortAnsi() {
        let broken = #"{"MintLight":{"background":[1,2,3],"foreground":[4,5,6],"muted":[7,8,9],"accent":[10,11,12],"selected":[13,14,15],"line":[16,17,18],"red":[19,20,21],"ansi":[[0,0,0]]}}"#
        XCTAssertThrowsError(try Palette.load(Data(broken.utf8)))
    }
}
