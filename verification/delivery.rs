//! Run from a clean CI workspace. The compiler and runtime are separate pins.
use std::{fs, path::Path, process::{Command,Stdio}};

fn source(path: &str, blob: &str) -> String {
    let file = Path::new("shared").join(path);
    let out = Command::new("git").arg("hash-object").arg(&file).output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(),blob);
    fs::read_to_string(file).unwrap()
}

fn run(name: &str, unit: &str, fixture: &str, expected: i32) {
    let dir = Path::new(name);
    fs::create_dir(dir).unwrap();
    let path = dir.join("main.atto");
    let object = dir.join("main.o");
    fs::write(&path,format!("{unit}\n{fixture}\n")).unwrap();
    let build = Command::new("compiler/target/debug/orescranelift")
        .arg("emit-hosted-nominal-object-v1").arg(path)
        .stdout(Stdio::from(fs::File::create(&object).unwrap())).status().unwrap();
    assert!(build.success());
    let link = Command::new("bash").arg("runtime/scripts/build-native-source-cli.sh")
        .arg(&object).arg(dir).status().unwrap();
    assert!(link.success());
    let outcome = Command::new(dir.join("native-cli")).stdin(Stdio::null()).status().unwrap();
    assert_eq!(outcome.code(),Some(expected),"{name}");
    println!("delivery {name} returned {expected}");
}

fn main() {
    let unit = source("stdlib/core/distributed/delivery.atto",
        "0bffe148e250e4cec9b1af1aa9ea90cd1334736c");
    let fixture = source("tests/fixtures/guests/core/distributed/delivery.atto",
        "819acc874187078d5074d69b3177119cb83795a9");
    run("original",&unit,&fixture,42);
    let changed = unit.replace("written_epoch == epoch && ","");
    assert_ne!(changed,unit);
    run("without-epoch",&changed,&fixture,44);
}
