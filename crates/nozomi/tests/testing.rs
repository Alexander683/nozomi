//! `nozomi test`, on the programs in `tests/testing`.

use std::path::Path;
use std::process::Command;

/// Did it end well, and what did it print?
fn test(args: &[&str]) -> (bool, String) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/testing");
    let out = Command::new(env!("CARGO_BIN_EXE_nozomi")).arg("test").args(args).current_dir(folder).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

const DOUBLES: &str = "\
`doubles_wrong` failed, main.nz:9:1
about to fail
error: this isn't true
  left:  4
  right: 5
  --> main.nz:11:10
   |
11 |   assert double 2 == 5
   |          ^^^^^^^^^^^^^

";

const HALF: &str = "\
`Order.half_of_an_odd_number` failed, order.nz:13:1
error: 3 is odd

";

const EXAMPLE: &str = "\
`Order.example_total_2` failed, order.nzi:8:9
error: this isn't true
  left:  3
  right: 4
 --> order.nzi:8:16
  |
8 | ///     assert total [1, 2] == total [2, 2]
  |                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^

";

/// A program that is built has no lines to show, so its text is in the error.
const WAITS: &str = "\
`waits_wrong` failed, waiting.nz:9:1
about to fail
error: this isn't true: `await later 1 == 3`
  left:  2
  right: 3
 --> waiting.nz:11:10

";

#[test]
fn all_tests_of_a_program() {
    let expected = format!("{DOUBLES}{HALF}{EXAMPLE}3 tests failed, 3 passed\n");
    assert_eq!(test(&["main.nz"]), (false, expected));
}

#[test]
fn the_tests_of_one_file() {
    let expected = format!("{HALF}{EXAMPLE}2 tests failed, 2 passed\n");
    assert_eq!(test(&["order.nz"]), (false, expected));
    assert_eq!(test(&["order.nzi", "even"]), (true, "1 test passed\n".into()));
}

#[test]
fn the_tests_with_a_name() {
    assert_eq!(test(&["main.nz", "doubles"]), (false, format!("{DOUBLES}1 test failed, 1 passed\n")));
    assert_eq!(test(&["main.nz", "nowhere"]), (false, "there is no test with `nowhere` in its name\n".into()));
}

#[test]
fn a_program_that_must_be_built() {
    assert_eq!(test(&["waiting.nz"]), (false, format!("{WAITS}1 test failed, 1 passed\n")));
}

#[test]
fn every_program_in_a_folder() {
    let (is_good, all) = test(&[]);
    assert!(!is_good);
    assert!(all.contains(&format!("{DOUBLES}{HALF}{EXAMPLE}{WAITS}4 tests failed, 4 passed\n")), "{all}");
    assert!(all.contains("error[unknown-name]: `missing` is not defined"), "{all}");
    assert!(all.ends_with("the tests of `broken/broken.nz` didn't run\n"), "{all}");
}

#[test]
fn what_it_cannot_do() {
    assert_eq!(test(&["--slow"]), (false, "`nozomi test` has no `--slow`\n".into()));
    let (is_good, out) = test(&["nowhere.nz"]);
    assert!(!is_good && out.starts_with("nowhere.nz: ") && out.contains("didn't run"), "{out}");
}

/// D421: without parentheses, a wrong comparison still shows both sides, and
/// the text of the condition is all of it.
#[test]
fn a_wrong_assert_without_parentheses() {
    let folder = std::env::temp_dir().join(format!("nozomi-testing-{}-assert", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let source = "let main () =\n  let a: u32 = 1\n  assert (a + 1) * 2 == 5\n";
    std::fs::write(folder.join("main.nz"), source).unwrap();
    let run = |program: &Path, args: &[&str]| {
        let out = Command::new(program).args(args).current_dir(&folder).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let nozomi = Path::new(env!("CARGO_BIN_EXE_nozomi"));

    let (is_good, err) = run(nozomi, &["run", "main.nz"]);
    assert!(!is_good && err.starts_with("error: this isn't true\n  left:  4\n  right: 5\n"), "{err}");
    assert!(err.contains("3 |   assert (a + 1) * 2 == 5\n  |          ^^^^^^^^^^^^^^^^\n"), "{err}");

    let (is_good, err) = run(nozomi, &["build", "main.nz", "-o", "program"]);
    assert!(is_good, "{err}");
    let (is_good, err) = run(&folder.join("program"), &[]);
    assert!(!is_good && err.starts_with("error: this isn't true: `(a + 1) * 2 == 5`\n  left:  4\n"), "{err}");
    std::fs::remove_dir_all(&folder).unwrap();
}
