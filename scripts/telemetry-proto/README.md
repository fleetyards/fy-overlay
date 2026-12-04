# Telemetry protos

Star Citizen ships its local `sc.game.telemetry.v1` gRPC service definitions as
protobuf descriptors inside `StarCitizen.exe`. Rebuild the `.proto` files after
each game build:

```sh
python extract_proto.py "<SC>/PTU/Bin64/StarCitizen.exe" out/
python print_proto.py out/types.proto.desc > ../../src-tauri/proto/sc/game/telemetry/v1/types.proto
python print_proto.py out/api.proto.desc   > ../../src-tauri/proto/sc/game/telemetry/v1/api.proto
```

Then add the two header comment lines back and note the build in them.
