//! The helper as the service starts it: the program `janus-file-text` this package builds, given the
//! open file as its stdin. Being an integration test, it also has `cargo test` build
//! `target/debug/janus-file-text`, which the tests of other packages that read a file end to end use
//! (`janus_file_text::testkit`).

use janus_base::sys::RealPath;
use janus_base::testkit::scratch;
use janus_file_text::{Reading, Why, read, testkit};
use std::path::Path;

const HELPER: &str = env!("CARGO_BIN_EXE_janus-file-text");

async fn read_bytes(at: &Path, bytes: &[u8]) -> Reading {
    std::fs::write(at, bytes).unwrap();
    read(Path::new(HELPER), std::fs::File::open(at).unwrap()).await.unwrap()
}

#[tokio::test]
async fn reads_a_file_in_the_helper() {
    let at = &scratch::dir("file-text").join("f");
    assert_eq!(read_bytes(at, "甲方".as_bytes()).await, Reading::Text { text: "甲方".into(), cut: false });
    assert_eq!(read_bytes(at, b"\0\0\0").await, Reading::Nothing(Why::Unknown));
    // The longest answer there can be: every character is written as six.
    let Reading::Text { text, cut: true } = read_bytes(at, &vec![8; 3 << 20]).await else { panic!() };
    assert_eq!(text.len(), janus_file_text::MAX_TEXT);
}

/// Zeros read as no format known here, were there the memory to hold them.
#[tokio::test]
async fn what_takes_more_memory_than_the_helper_may_only_costs_the_file_its_text() {
    let at = scratch::dir("file-text-large").join("f");
    std::fs::File::create(&at).unwrap().set_len(1100 << 20).unwrap();
    let came = read(Path::new(HELPER), std::fs::File::open(&at).unwrap()).await.unwrap();
    assert_eq!(came, Reading::Nothing(Why::Broken));
}

#[tokio::test]
async fn a_missing_helper_is_an_error_and_says_nothing_of_the_file() {
    let at = scratch::dir("file-text-missing").join("f");
    std::fs::write(&at, "x").unwrap();
    assert!(read(Path::new("/nonexistent/janus"), std::fs::File::open(&at).unwrap()).await.is_err());
}

#[test]
fn the_testkit_finds_the_helper() {
    assert_eq!(testkit::helper().real_path().unwrap(), Path::new(HELPER).real_path().unwrap());
}
