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
        XCTAssertTrue(editor.waitForExistence(timeout: 5))
        XCTAssertEqual(editor.value as? String, "--- \"\(word)\"")
    }

    func testSecretNote() {
        let app = XCUIApplication()
        app.launch()
        app.buttons["New note"].tap()
        app.alerts.textFields.firstMatch.typeText("Secret \(Int(Date().timeIntervalSince1970))")
        app.alerts.buttons["Create"].tap()
        let editor = app.textViews["Note text"]
        XCTAssertTrue(editor.waitForExistence(timeout: 5))
        editor.typeText("Zebra")
        app.buttons["Done"].tap()
        app.buttons["Note options"].tap()
        app.buttons["Encrypt with password…"].tap()
        let fields = app.alerts.secureTextFields
        XCTAssertTrue(fields.firstMatch.waitForExistence(timeout: 5))
        fields.element(boundBy: 0).tap()
        fields.element(boundBy: 0).typeText("one")
        fields.element(boundBy: 1).tap()
        fields.element(boundBy: 1).typeText("one")
        app.alerts.buttons["Encrypt"].tap()
        XCTAssertTrue(editor.waitForExistence(timeout: 5))
        app.buttons["Note options"].tap()
        app.buttons["Lock"].tap()
        let password = app.secureTextFields["Password"]
        XCTAssertTrue(password.waitForExistence(timeout: 5))
        XCTAssertFalse(editor.exists)
        password.tap()
        password.typeText("one")
        app.buttons["Unlock"].tap()
        XCTAssertTrue(editor.waitForExistence(timeout: 5))
        XCTAssertEqual(editor.value as? String, "---\nencrypted: true\n---\nZebra")
    }

    func testFolderAndWritingTools() {
        let app = XCUIApplication()
        app.launch()
        let stamp = Int(Date().timeIntervalSince1970)
        let folder = "Folder \(stamp)"
        let name = "Trip \(stamp)"
        app.buttons["New folder"].tap()
        app.alerts.textFields.firstMatch.typeText(folder)
        app.alerts.buttons["Create"].tap()
        let entry = app.staticTexts[folder]
        XCTAssertTrue(entry.waitForExistence(timeout: 5))
        entry.tap()
        app.buttons["New note"].tap()
        app.alerts.textFields.firstMatch.typeText(name)
        app.alerts.buttons["Create"].tap()
        let editor = app.textViews["Note text"]
        XCTAssertTrue(editor.waitForExistence(timeout: 5))
        editor.typeText("/h2\nPacking\n")
        app.buttons["Task"].tap()
        editor.typeText("Passport")
        XCTAssertEqual(editor.value as? String, "## Packing\n- [ ] Passport")
        app.buttons["Done"].tap()
        app.buttons["Note options"].tap()
        app.buttons["Favorite"].tap()
        app.navigationBars.buttons.firstMatch.tap()
        app.navigationBars.buttons.firstMatch.tap()
        app.segmentedControls.buttons["Favorites"].tap()
        XCTAssertTrue(app.staticTexts[name].waitForExistence(timeout: 5))
    }

    func testFormattedEditing() {
        let app = XCUIApplication()
        app.launch()
        let name = "Test \(Int(Date().timeIntervalSince1970))"
        app.buttons["New note"].tap()
        app.alerts.textFields.firstMatch.typeText(name)
        app.alerts.buttons["Create"].tap()
        let editor = app.textViews["Note text"]
        XCTAssertTrue(editor.waitForExistence(timeout: 5))

        // Return continues the list, and ends it on an empty item. The cursor is ready to type.
        editor.typeText("- [ ] Pack\nFood\n\nSee [[\(name)]] **now**")
        let text = "- [ ] Pack\n- [ ] Food\nSee [[\(name)]] **now**"
        XCTAssertEqual(editor.value as? String, text)
        app.buttons["Done"].tap()
        XCTAssertFalse(app.keyboards.firstMatch.exists)

        // Tapping the drawn checkbox changes the Markdown without opening the keyboard.
        let checked = text.replacingOccurrences(of: "- [ ] Pack", with: "- [x] Pack")
        let origin = editor.coordinate(withNormalizedOffset: .zero)
        let top = app.navigationBars.firstMatch.frame.maxY - editor.frame.minY
        let checkbox = origin.withOffset(CGVector(dx: 27, dy: max(top, 0) + 24))
        checkbox.tap()
        XCTAssertEqual(editor.value as? String, checked)
        XCTAssertFalse(app.keyboards.firstMatch.exists)

        // The link leads to the same note, which must already be saved.
        origin.withOffset(CGVector(dx: 100, dy: max(top, 0) + 78)).tap()
        XCTAssertFalse(app.keyboards.firstMatch.waitForExistence(timeout: 1))
        XCTAssertEqual(editor.value as? String, checked)
        // Going back shows what was changed in the copy of the note on top.
        checkbox.tap()
        XCTAssertEqual(editor.value as? String, text)
        app.navigationBars.buttons.firstMatch.tap()
        let undone = NSPredicate(format: "value == %@", text)
        wait(for: [expectation(for: undone, evaluatedWith: editor)], timeout: 5)
        app.navigationBars.buttons.firstMatch.tap()
        // The alphabetic Files list only materializes visible rows in large vaults.
        let recent = app.segmentedControls.buttons["Recent"]
        XCTAssertTrue(recent.waitForExistence(timeout: 5))
        recent.tap()
        XCTAssertTrue(app.staticTexts[name].waitForExistence(timeout: 5))
    }
}
