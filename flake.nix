{
  description = "Berth local Freenet development";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
      upstream = name: sha256: pkgs.stdenvNoCC.mkDerivation {
        pname = name;
        version = "1.0.0";
        src = pkgs.fetchurl {
          url = "https://github.com/freenet/freenet-core/releases/download/v1.0.0/${name}-x86_64-unknown-linux-musl.tar.gz";
          inherit sha256;
        };
        sourceRoot = ".";
        installPhase = "install -Dm755 ${name} $out/bin/${name}";
      };
      runtime = with pkgs; [
        util-linux iproute2
        (upstream "freenet" "c4b7d1bda2b5fc06fc01bbea9a247c70bbf64b13c7ea44df81d557377077affc")
        (upstream "fdev" "0e6ab0e18f6cead5db497001f8aad6f51393f63e241cacdf857400ee6659888f")
      ];
      berth = pkgs.rustPlatform.buildRustPackage {
        pname = "berth";
        version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
        src = pkgs.lib.cleanSource ./.;
        cargoLock.lockFile = ./Cargo.lock;
        # Our build scripts never edit vendored sources. Keep the locked
        # dependency tree read-only instead of copying it into tmpfs.
        cargoDepsHook = ''
          cargoVendorDir=../cargo-vendor-dir
          ln -s "$cargoDeps" "$sourceRoot/$cargoVendorDir"
        '';
        nativeBuildInputs = [ pkgs.makeWrapper ];
        postInstall = ''
          wrapProgram $out/bin/berth --prefix PATH : ${pkgs.lib.makeBinPath runtime} \
            --suffix PATH : ${pkgs.lib.makeBinPath [ pkgs.python3 pkgs.openssh ]}
        '';
        meta.mainProgram = "berth";
      };
    in {
      packages.${system} = {
        default = berth;
        lighthouse-driver = import ./nix/lighthouse.nix { inherit pkgs runtime; };
        lighthouse-suite-driver = import ./nix/lighthouse.nix { inherit pkgs runtime; suite = true; };
        nixos-test = import ./nix/compatibility.nix { inherit pkgs berth; };
      };
      checks.${system}.default = berth;
      # Keep browser dependencies out of the ordinary CLI and default shell.
      devShells.${system} = {
        lighthouse = pkgs.mkShell {
          packages = runtime ++ (with pkgs; [
            gnumake git bubblewrap (python3.withPackages (ps: [ ps.cryptography ]))
          ]);
        };
        guestbook = pkgs.mkShell {
          packages = [ berth ] ++ runtime ++ (with pkgs; [
            rustc cargo gnumake python3 nodejs xdg-utils nushell git b3sum xxd
          ]);
          BERTH_PLAYWRIGHT = "${pkgs.playwright-driver}";
          PLAYWRIGHT_BROWSERS_PATH = pkgs.playwright-driver.selectBrowsers {
            withWebkit = false;
            withChromium = false;
            withFfmpeg = false;
          };
        };
        default = pkgs.mkShell {
          packages = [ berth ] ++ runtime ++ (with pkgs; [ rustc cargo rustfmt clippy gnumake python3 nodejs ]);
        };
      };
    };
}
