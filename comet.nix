{
  pkgs,
  lib,
}:

pkgs.rustPlatform.buildRustPackage {
  pname = "comet";
  version = "unstable-2026-09-12";
  src = pkgs.fetchFromGitHub {
    owner = "iced-rs";
    repo = "comet";
    rev = "3f75f3240edc1719df584810337bc7df010327d8"; # 0.14.0
    hash = "sha256-lwo0O8aivR4PqRZxFiiWEX7l6gNXsD0Oibn7s45XY+8=";
  };

  cargoHash = "sha256-Tw0zvk3G3cd3h/MwH/zesK/F17l5S5cke6fVfqRnq4E=";

  nativeBuildInputs = with pkgs; [
    pkg-config
  ];

  buildInputs = with pkgs; [
    zstd
    makeWrapper
  ];

  postInstall = ''
    wrapProgram $out/bin/iced_comet \
      --prefix LD_LIBRARY_PATH : ${
        lib.makeLibraryPath (
          with pkgs;
          [
            libxkbcommon
            vulkan-loader
            wayland
          ]
        )
      }
  '';
}
