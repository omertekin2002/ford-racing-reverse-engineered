//! The save file against files of the original.

mod common;

use fr3_career::Career;
use fr3_career::save::{LoadError, load, save};

/// Compares two save files; only the address at offset 20 may differ.
fn same(mine: &[u8], golden: &[u8]) {
    assert_eq!(mine.len(), golden.len());
    let differs = |i: &usize| mine[*i] != golden[*i] && !(20..24).contains(i);
    let bad: Vec<usize> = (0..mine.len()).filter(differs).collect();
    assert!(
        bad.is_empty(),
        "{} bytes differ, first at {:?}",
        bad.len(),
        &bad[..bad.len().min(8)]
    );
}

/// A new game with a profile "bob" gives the original's file byte for byte: options, unlocks and 9345 random records.
#[test]
fn new_profile() {
    let mut c = Career::new(&common::game, 0).unwrap();
    c.current = Some(0);
    c.name_profile("bob");
    let golden = common::data("new_profile.sav");
    assert_eq!(golden.len(), 336_457);
    same(&save(&c), &golden);
}

#[test]
fn reads_its_own_and_refuses_others() {
    let golden = common::data("new_profile.sav");
    let mut c = Career::new(&common::game, 0).unwrap();
    assert_eq!(load(&mut c, &golden), Ok(()));
    assert_eq!(c.current, Some(0));
    assert_eq!(c.profile().unwrap().name.to_string(), "bob");
    same(&save(&c), &golden);
    let mut other = golden.clone();
    other[24] ^= 1;
    assert_eq!(load(&mut c, &other), Err(LoadError::WrongLayout));
    assert_eq!(load(&mut c, &[]), Err(LoadError::Unreadable));
    assert_eq!(load(&mut c, &golden[..20]), Err(LoadError::WrongLayout));
}
