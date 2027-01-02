//! Run from a clean CI workspace. The native guest uses the nominal entry ABI.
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
    let binary = dir.join("scalar");
    let link = Command::new("rustc").args(["--edition","2021","verification/nominal.rs","-C"])
        .arg(format!("link-arg={}",object.display())).arg("-o").arg(&binary).status().unwrap();
    assert!(link.success());
    let outcome = Command::new(binary).stdin(Stdio::null()).output().unwrap();
    assert!(outcome.status.success(),"{name}: {}",String::from_utf8_lossy(&outcome.stderr));
    assert_eq!(String::from_utf8(outcome.stdout).unwrap().trim(),expected.to_string(),"{name}");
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
