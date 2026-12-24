{
  aws-lc,
  lib,
  pkg-config,
  rustPlatform,
}:
rustPlatform.buildRustPackage {
  pname = "dash";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./Cargo.lock
      ./Cargo.toml
      ./src
    ];
  };

  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ aws-lc ];

  meta = {
    license = lib.licenses.gpl3Only;
    mainProgram = "dash";
  };
}
