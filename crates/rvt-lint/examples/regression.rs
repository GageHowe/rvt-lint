use std::process::Command;
use colored::*;

fn main() {
    println!("{}", "Running regression tests...".bold().cyan());

    let tests = vec![
        ("test-scripts/cursed-bus.rvt", true),
        ("test-scripts/invalid/double_on_death.rvt", false),
        ("test-scripts/invalid/bad_syntax.rvt", false),
        ("test-scripts/invalid/incomplete.rvt", false),
        ("test-scripts/invalid/unclosed_block.rvt", false),
    ];

    let mut failed = 0;

    for (path, expected_pass) in tests {
        print!("Testing {}... ", path);
        let status = Command::new("cargo")
            .args(["run", "--quiet", "--", path])
            .status()
            .expect("failed to execute process");

        if status.success() == expected_pass {
            println!("{}", "OK".green());
        } else {
            println!("{}", "FAIL".red());
            failed += 1;
        }
    }

    // Test globbing
    print!("Testing glob pattern 'test-scripts/invalid/*.rvt'... ");
    let status = Command::new("cargo")
        .args(["run", "--quiet", "--", "test-scripts/invalid/*.rvt"])
        .status()
        .expect("failed to execute process");
    
    if !status.success() {
        println!("{}", "OK (correctly failed)".green());
    } else {
        println!("{}", "FAIL (should have failed)".red());
        failed += 1;
    }

    if failed == 0 {
        println!("\n{}", "All regression tests passed!".bold().green());
        std::process::exit(0);
    } else {
        println!("\n{}", format!("{} tests failed.", failed).bold().red());
        std::process::exit(1);
    }
}
