use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed=Canopus.toml");
    let manifest = fs::read_to_string("Canopus.toml")
        .expect("read Canopus.toml")
        .parse::<toml::Table>()
        .expect("parse Canopus.toml");
    let module = &manifest["module"];
    let version = env::var("CARGO_PKG_VERSION").expect("Cargo package version");
    assert_eq!(
        module["version"].as_str(),
        Some(version.as_str()),
        "Cargo.toml and Canopus.toml must declare the same application version"
    );
    let code = module["version_code"].as_integer().expect("version code");
    let abi = module["canopus_abi"].as_str().expect("Canopus ABI");
    let profile = env::var("PROFILE").expect("Cargo build profile");
    let target = env::var("TARGET").expect("Rust target triple");
    println!("cargo:rustc-env=BANDTOTP_VERSION_CODE={code}");
    println!("cargo:rustc-env=BANDTOTP_CANOPUS_ABI={abi}");
    println!("cargo:rustc-env=BANDTOTP_BUILD_PROFILE={profile}");
    println!("cargo:rustc-env=BANDTOTP_BUILD_TARGET={target}");
}
