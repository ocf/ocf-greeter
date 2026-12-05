{
  pkgs,
  lib,
  craneLib,
  symlinkJoin,
}:

let
  pname = "ocf-greeter";
  version = "1.1.0";
  meta = with lib; {
    description = "Greeter for OCF desktops";
    homepage = "https://github.com/ocf/ocf-greeter";
    platforms = platforms.linux;
    mainProgram = "ocf-greeter";
  };
  unwrapped = craneLib.buildPackage {
    inherit pname version meta;
    src = craneLib.cleanCargoSource ./.;
    COSMIC_ICONS_PATH = pkgs.cosmic-icons;
  };
in
symlinkJoin {
  inherit pname version meta;
  paths = [ unwrapped ];

  buildInputs = with pkgs; [
    makeWrapper
    fontconfig
    ibm-plex
  ];

  postBuild = ''
    wrapProgram $out/bin/ocf-greeter \
      --prefix LD_LIBRARY_PATH : ${
        lib.makeLibraryPath (
          with pkgs;
          [
            libxkbcommon
            vulkan-loader
            wayland
          ]
        )
      } \
      --prefix FONTCONFIG_FILE : ${
        pkgs.makeFontsConf {
          fontDirectories = [
            pkgs.ibm-plex
          ];
        }
      }
  '';
}
