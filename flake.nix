{
  description = "Fast, minimal, lightweight autoclicker for Windows and Linux";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f (import nixpkgs { inherit system; }));
    in
    {
      packages = forAllSystems (pkgs:
        let
          v-autoclicker = pkgs.rustPlatform.buildRustPackage {
            pname = "v-autoclicker";
            version = "0.16.0";

            src = ./.;

            cargoLock.lockFile = ./Cargo.lock;

            buildFeatures = [ "gui" ];
            nativeBuildInputs = [ pkgs.pkg-config ];

            env.V_AUTOCLICKER_DISTRO = "1";

            postInstall = ''
              install -Dm644 packaging/aur/v-autoclicker-git/io.github.savvhurt.VAutoClicker.desktop \
                "$out/share/applications/io.github.savvhurt.VAutoClicker.desktop"
              install -Dm644 assets/icon/v-autoclicker.svg \
                "$out/share/icons/hicolor/scalable/apps/v-autoclicker.svg"
              install -Dm644 packaging/aur/v-autoclicker-git/99-v-autoclicker-uinput.rules \
                "$out/lib/udev/rules.d/99-v-autoclicker-uinput.rules"
              install -Dm644 packaging/aur/v-autoclicker-git/v-autoclicker-uinput.conf \
                "$out/lib/modules-load.d/v-autoclicker-uinput.conf"
            '';

            meta = {
              description = "Fast, minimal, lightweight autoclicker for Windows and Linux";
              homepage = "https://github.com/savvhurt/V-AutoClicker";
              license = pkgs.lib.licenses.mit;
              platforms = pkgs.lib.platforms.linux;
              mainProgram = "v-autoclicker";
            };
          };
        in
        {
          inherit v-autoclicker;
          default = v-autoclicker;
        });

      apps = forAllSystems (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.default}/bin/v-autoclicker";
        };
      });
    };
}
