use assert_cmd::Command;
use chrono::Utc;
use diesel::prelude::*;
use predicates::prelude::*;
use rstest::rstest;
use serial_test::serial;
use tempdir::TempDir;
use workingon::models::NewTodo;
use workingon::schema::todos::dsl::*;
use workingon::{encode_id, establish_connection, get_todo};

// Helper function to get the latest TODO from the database
fn get_latest_todo() -> Option<(String, workingon::models::Todos)> {
    let connection = &mut establish_connection();
    let results = todos
        .select(workingon::models::Todos::as_select())
        .order_by(id.desc())
        .limit(1)
        .load(connection)
        .expect("Error loading todos");

    if results.is_empty() {
        None
    } else {
        let todo = results.into_iter().next().unwrap();
        let encoded_id = encode_id(todo.id.try_into().unwrap());
        Some((encoded_id, todo))
    }
}

#[rstest]
#[case("version")]
#[case("-v")]
#[case("--version")]
fn test_version_command(#[case] command: &str) {
    Command::cargo_bin("workingon")
        .unwrap()
        .args([command])
        .assert()
        .success()
        .stdout(
            predicate::str::starts_with("workingon version")
                .and(predicate::str::contains("workingon version").count(1)),
        );
}

#[rstest]
fn test_locate_db() {
    Command::cargo_bin("workingon")
        .unwrap()
        .args(["locate-db"])
        .assert()
        .success()
        .stdout(
            predicate::str::ends_with("todos.sqlite3\n")
                .and(predicate::str::contains("todos.sqlite3").count(1)),
        );
}

#[rstest]
fn test_help_command() {
    Command::cargo_bin("workingon")
        .unwrap()
        .args(["--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("CLI to track what you\'re working on").count(1));
}

#[rstest]
fn test_no_command() {
    Command::cargo_bin("workingon")
        .unwrap()
        .assert()
        .code(2)
        .stderr(predicate::str::contains("CLI to track what you\'re working on").count(1));
}

#[test]
fn test_list_empty() {
    let tmp_dir = TempDir::new("workingon_test").expect("cannot make temp directory for test");
    Command::cargo_bin("workingon")
        .unwrap()
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("There's nothing to do currently :)").count(1));
}

#[test]
fn test_list_alias_ls() {
    let tmp_dir = TempDir::new("workingon_test").expect("cannot make temp directory for test");
    Command::cargo_bin("workingon")
        .unwrap()
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["ls"])
        .assert()
        .success()
        .stdout(predicate::str::contains("There's nothing to do currently :)").count(1));
}

#[test]
fn test_add_todo_with_title() {
    let tmp_dir = TempDir::new("workingon_test").expect("cannot make temp directory for test");
    // Set a mock editor to avoid interactive prompts
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["add", "Test TODO"])
        .assert()
        .success()
        .stdout(predicate::str::is_match(".+ created").unwrap().count(1));
}

#[test]
fn test_add_no_edit() {
    let dir = TempDir::new("workingon_test").unwrap();
    let edit_file = dir.path().join("TODO_EDITMSG");
    std::fs::write(&edit_file, "unfinished notes").unwrap();

    Command::cargo_bin("workingon")
        .unwrap()
        .env("WORKINGON_DATA_DIR", dir.path())
        .env("EDITOR", dir.path().join("missing-editor"))
        .args([
            "add",
            "--no-edit",
            "--complete",
            "--due",
            "Monday 9am",
            "Pick up groceries",
        ])
        .assert()
        .success();

    let mut conn = workingon::establish_connection_to(&dir.path().join("todos.sqlite3"));
    let saved = workingon::get_todos(&mut conn);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].title, "Pick up groceries");
    assert!(saved[0].notes.is_empty());
    assert!(saved[0].completed.is_some());
    assert!(saved[0].due.is_some());
    assert_eq!(
        std::fs::read_to_string(edit_file).unwrap(),
        "unfinished notes"
    );
}

#[test]
fn test_add_todo_without_title() {
    let tmp_dir = TempDir::new("workingon_test").expect("cannot make temp directory for test");
    // Set a mock editor to avoid interactive prompts
    let mut cmd = Command::cargo_bin("workingon").unwrap();
    cmd.env("EDITOR", "-");
    cmd.env("WORKINGON_DATA_DIR", tmp_dir.path());

    cmd.args(["add"])
        .assert()
        .success()
        .stdout(predicate::str::is_match(".+ created").unwrap().count(1));
}

#[test]
fn test_add_and_list_todos() {
    let tmp_dir = TempDir::new("workingon_test").expect("cannot make temp directory for test");
    // Add a TODO
    let mut cmd = Command::cargo_bin("workingon").unwrap();
    cmd.env("EDITOR", "-");
    cmd.env("WORKINGON_DATA_DIR", tmp_dir.path());

    cmd.args(["add", "First TODO"]).assert().success();

    // Add another TODO
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["add", "Second TODO"])
        .assert()
        .success();

    // List TODOs
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("First TODO").count(1))
        .stdout(predicate::str::contains("Second TODO").count(1));
}

#[test]
#[serial]
fn test_add_and_show_todo() {
    let tmp_dir = TempDir::new("workingon_test").expect("cannot make temp directory for test");

    // Set environment variable for the test
    std::env::set_var(
        "WORKINGON_DATA_DIR",
        tmp_dir.path().to_string_lossy().to_string(),
    );
    std::env::set_var("EDITOR", "-");

    // Add a TODO using the library
    workingon::add_todo(
        &mut establish_connection(),
        &NewTodo {
            title: "First TODO",
            notes: "",
            created: Utc::now(),
        },
    );

    // Get the TODO ID directly from the database
    let (todo_id, _todo) = get_latest_todo().expect("No todo found");

    // Verify the TODO was added by listing
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["ls"])
        .assert()
        .success()
        .stdout(predicate::str::contains("First TODO").count(1));

    // Complete the TODO via CLI
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["complete", &todo_id])
        .assert()
        .success();

    // Show the TODO via CLI and ensure UTC is not displayed
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["show", &todo_id])
        .assert()
        .success()
        .stdout(predicate::str::contains("First TODO").count(1))
        .stdout(predicate::str::contains("UTC").not());
}

#[test]
#[serial]
fn test_complete_and_reopen_todo() {
    let tmp_dir = TempDir::new("workingon_test").expect("cannot make temp directory for test");

    // Set environment variable for the test
    std::env::set_var(
        "WORKINGON_DATA_DIR",
        tmp_dir.path().to_string_lossy().to_string(),
    );
    std::env::set_var("EDITOR", "-");

    // Add a TODO using the library
    workingon::add_todo(
        &mut establish_connection(),
        &NewTodo {
            title: "Complete and Reopen Test TODO",
            notes: "",
            created: Utc::now(),
        },
    );

    // Get the TODO ID directly from the database
    let (todo_id, todo) = get_latest_todo().expect("No todo found");

    // Verify it's not completed initially
    assert!(todo.completed.is_none());

    // Complete the TODO via CLI
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["complete", &todo_id])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("completed, if this was a mistake reopen with `").count(1),
        );

    // Verify it's completed by checking the database
    let connection = &mut workingon::establish_connection();
    let completed_results = todos
        .select(workingon::models::Todos::as_select())
        .filter(id.eq(todo.id))
        .load(connection)
        .expect("Error loading todos");

    assert_eq!(completed_results.len(), 1);
    assert!(completed_results[0].completed.is_some());

    // Reopen the TODO via CLI
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["reopen", &todo_id])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("reopened, if this was a mistake complete with `").count(1),
        );

    // Verify it's reopened by checking the database
    let reopened_results = todos
        .select(workingon::models::Todos::as_select())
        .filter(id.eq(todo.id))
        .load(connection)
        .expect("Error loading todos");

    assert_eq!(reopened_results.len(), 1);
    assert!(reopened_results[0].completed.is_none());
}

#[test]
#[serial]
fn test_list_flags_precedence() {
    let tmp_dir = TempDir::new("workingon_test").expect("cannot make temp directory for test");

    // Set environment variable for the test
    std::env::set_var(
        "WORKINGON_DATA_DIR",
        tmp_dir.path().to_string_lossy().to_string(),
    );
    std::env::set_var("EDITOR", "-");

    // Add an open TODO
    workingon::add_todo(
        &mut establish_connection(),
        &NewTodo {
            title: "Open TODO",
            notes: "",
            created: Utc::now(),
        },
    );

    // Add a completed TODO
    workingon::add_todo(
        &mut establish_connection(),
        &NewTodo {
            title: "Completed TODO",
            notes: "",
            created: Utc::now(),
        },
    );
    let (completed_todo_id, _) = get_latest_todo().expect("No todo found");
    workingon::complete_todo(&mut establish_connection(), &completed_todo_id, None);

    // Test 1: Default (no flags) should show only open TODOs
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Open TODO").count(1))
        .stdout(predicate::str::contains("Completed TODO").not());

    // Test 2: --open flag should show only open TODOs (same as default)
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["list", "--open"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Open TODO").count(1))
        .stdout(predicate::str::contains("Completed TODO").not());

    // Test 3: --completed flag should show only completed TODOs
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["list", "--completed"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Open TODO").not())
        .stdout(predicate::str::contains("Completed TODO").count(1));

    // Test 4: --all flag should show both completed and open TODOs
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["list", "--all"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Open TODO").count(1))
        .stdout(predicate::str::contains("Completed TODO").count(1));

    // Test 5: --all takes precedence over --completed
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["list", "--all", "--completed"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Open TODO").count(1))
        .stdout(predicate::str::contains("Completed TODO").count(1));

    // Test 6: --all takes precedence over --open
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["list", "--all", "--open"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Open TODO").count(1))
        .stdout(predicate::str::contains("Completed TODO").count(1));
}

#[test]
#[serial]
fn test_add_and_complete() {
    let tmp_dir = TempDir::new("workingon_test").expect("cannot make temp directory for test");

    std::env::set_var(
        "WORKINGON_DATA_DIR",
        tmp_dir.path().to_string_lossy().to_string(),
    );
    std::env::set_var("EDITOR", "-");

    // Test 1: Default (no flags) should show only open TODOs
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["add", "--complete", "Completed TODO"])
        .assert()
        .success()
        .stdout(predicate::str::contains("created and was subsequently completed").count(1));

    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["list", "--open"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Completed TODO").not());

    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args(["list", "--completed"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Completed TODO").count(1));
}

#[test]
#[serial]
fn test_set_duetime() {
    let tmp_dir = TempDir::new("workingon_test").expect("cannot make temp directory for test");

    std::env::set_var(
        "WORKINGON_DATA_DIR",
        tmp_dir.path().to_string_lossy().to_string(),
    );
    std::env::set_var("EDITOR", "-");

    let created_todo = workingon::add_todo(
        &mut establish_connection(),
        &NewTodo {
            title: "test_set_duetime",
            notes: "",
            created: Utc::now(),
        },
    );
    // Set same due date as in help message to make sure the example works
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args([
            "due",
            &crate::encode_id(created_todo.id.try_into().unwrap()),
            "Monday 9am",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("is due at:").count(1));
    let updated_todo = get_todo(
        &mut establish_connection(),
        &crate::encode_id(created_todo.id.try_into().unwrap()),
    );
    // Make sure command changed database
    assert!(updated_todo.due.is_some());
    // Set no due date
    Command::cargo_bin("workingon")
        .unwrap()
        .env("EDITOR", "-")
        .env("WORKINGON_DATA_DIR", tmp_dir.path())
        .args([
            "due",
            &crate::encode_id(created_todo.id.try_into().unwrap()),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("is due at: no set time").count(1));
    let updated_todo = get_todo(
        &mut establish_connection(),
        &crate::encode_id(created_todo.id.try_into().unwrap()),
    );
    assert!(updated_todo.due.is_none());
}
