use prost::Message;

fn main() {
    // The game's telemetry service definitions (see scripts/telemetry-proto).
    // protox parses them in Rust, so no protoc install is needed.
    let fds = protox::compile(["sc/game/telemetry/v1/api.proto"], ["proto"]).expect("telemetry protos");
    // The descriptors are also embedded, so the telemetry dashboard can show
    // every field by name without hand-written mapping.
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("telemetry_descriptors.bin"), fds.encode_to_vec()).unwrap();
    tonic_prost_build::configure()
        .build_server(false)
        .compile_fds(fds)
        .expect("telemetry codegen");
    println!("cargo:rerun-if-changed=proto");
    tauri_build::build()
}
