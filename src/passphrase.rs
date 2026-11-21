use rand::{rngs::OsRng, seq::SliceRandom};

use crate::air::Entry;

impl Entry {
    pub fn generate_password() -> String {
        let words: Vec<_> = include_str!("../resources/wordlists/words.txt")
            .split_ascii_whitespace().collect();
        (0..6).map(|_| *words.choose(&mut OsRng).unwrap()).collect::<Vec<_>>().join(" ")
    }
}
