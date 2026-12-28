import XCTest

final class EmeraldUITests: XCTestCase {
    func testCreateEditSearchAndReopen() {
        let app = XCUIApplication()
        app.launch()
        let name = "Test \(Int(Date().timeIntervalSince1970))"
        let word = "marker\(Int(Date().timeIntervalSince1970))"

        app.buttons["New note"].tap()
        let field = app.alerts.textFields.firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.typeText(name)
        app.alerts.buttons["Create"].tap()

        let editor = app.textViews["Note text"]
        XCTAssertTrue(editor.waitForExistence(timeout: 5))
        editor.tap()
        editor.typeText("--- \"\(word)\"")
        // Leaving at once checks that closing a note saves it.
        app.navigationBars.buttons.firstMatch.tap()

        app.terminate()
        app.launch()
        let search = app.searchFields.firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 5))
        search.tap()
        search.typeText(word)
        let hit = app.staticTexts[name]
        XCTAssertTrue(hit.waitForExistence(timeout: 5))
        hit.tap()
        // Notes with text open formatted.
        let edit = app.buttons["Edit"]
        XCTAssertTrue(edit.waitForExistence(timeout: 5))
        edit.tap()
        XCTAssertTrue(editor.waitForExistence(timeout: 5))
        XCTAssertEqual(editor.value as? String, "--- \"\(word)\"")

        editor.tap()
        editor.typeText("\n## Trail\n- [ ] Pack\nSee [[\(name)]]")
        app.buttons["Done"].tap()
        XCTAssertTrue(app.staticTexts["Trail"].waitForExistence(timeout: 5))
        let task = app.buttons["Pack"]
        XCTAssertEqual(task.value as? String, "Not done")
        task.tap()
        XCTAssertEqual(task.value as? String, "Done")
        app.links[name].tap()
        XCTAssertTrue(task.waitForExistence(timeout: 5))
        XCTAssertEqual(task.value as? String, "Done")
        // Going back shows what was changed in the copy of the note on top.
        task.tap()
        app.navigationBars.buttons.firstMatch.tap()
        let undone = NSPredicate(format: "value == %@", "Not done")
        wait(for: [expectation(for: undone, evaluatedWith: task)], timeout: 5)
    }
}
