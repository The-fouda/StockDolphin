import XCTest

/// Enters a round by tapping, as the user would, and takes the screenshots.
final class FlowTests: XCTestCase {
    func testFlow() {
        let app = XCUIApplication()
        app.launch()
        for id in ["6-6", "6-5", "4-3", "3-3", "2-1", "1-0", "0-0"] { app.buttons["tile-\(id)"].tap() }
        shot("1-setup")
        app.buttons["start-opponent"].tap()
        app.buttons["tile-6-3"].tap()
        XCTAssertTrue(app.buttons["best-move"].waitForExistence(timeout: 15))
        sleep(3)
        shot("2-advice")
        app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'slot-'")).firstMatch.tap()
        XCTAssertTrue(app.buttons["opponent-draw"].waitForExistence(timeout: 5))
        app.buttons["opponent-draw"].tap()
        shot("3-opponent")
        app.buttons["undo"].tap()
        for _ in 0..<3 { app.buttons["opponent-draw"].tap() }
        app.buttons["tile-6-4"].tap()
        XCTAssertTrue(app.buttons["best-move"].waitForExistence(timeout: 15))
        sleep(2)
        shot("4-table")
    }

    private func shot(_ name: String) {
        let a = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        a.name = name
        a.lifetime = .keepAlways
        add(a)
    }
}
