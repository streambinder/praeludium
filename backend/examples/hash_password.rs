//! Print the Argon2id PHC hash of one password, for the
//! manual account setup in the database. The password
//! reads without echo from the terminal, twice for
//! confirmation; piped input reads one line, so a
//! password manager can feed it. The plaintext never
//! appears in arguments, shell history, or a file, and
//! only the PHC string prints.
//!
//! Run: `cargo run --example hash_password`

use std::io::{BufRead, IsTerminal};

fn main() {
    let password = if std::io::stdin().is_terminal() {
        let first = rpassword::prompt_password("Password: ").expect("read password");
        let second = rpassword::prompt_password("Repeat: ").expect("read password");
        if first != second {
            eprintln!("passwords do not match");
            std::process::exit(1);
        }
        first
    } else {
        let mut line = String::new();
        std::io::stdin()
            .lock()
            .read_line(&mut line)
            .expect("read password");
        line.trim_end_matches(['\n', '\r']).to_string()
    };
    // The same policy the application enforces: 12 to
    // 128 runes. A hash for a weaker password would
    // plant an account the login policy never accepted.
    let runes = password.chars().count();
    if !(12..=128).contains(&runes) {
        eprintln!("password must hold 12 to 128 characters");
        std::process::exit(1);
    }
    match praeludium::auth::hash_password(&password) {
        Ok(hash) => println!("{hash}"),
        Err(err) => {
            eprintln!("hash failed: {err}");
            std::process::exit(1);
        }
    }
}
