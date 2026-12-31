{ pkgs, runtime, suite ? false }:
let
  guest = { ... }: {
    documentation.enable = false;
    virtualisation.memorySize = 2048;
    virtualisation.cores = 2;
    services.openssh.enable = true;
    services.openssh.settings.PasswordAuthentication = false;
    users.users.operator.isNormalUser = true;
    environment.systemPackages = runtime ++ (with pkgs; [
      (if suite then python3.withPackages (ps: [ ps.cryptography ]) else python3) patchelf
      (writeShellScriptBin "berth" ''exec /opt/berth "$@"'')
    ]) ++ pkgs.lib.optionals suite [ pkgs.bubblewrap ];
    environment.etc."loader".text = pkgs.stdenv.cc.bintools.dynamicLinker;
    environment.etc."libs".text = pkgs.lib.makeLibraryPath [ pkgs.stdenv.cc.cc.lib pkgs.glibc ];
  };
in (pkgs.testers.runNixOSTest {
  name = "berth-lighthouse";
  nodes = { east = guest; west = guest; };
  testScript = if suite then builtins.readFile ../experiments/lighthouse/guests.py else builtins.readFile ../tests/integration/lighthouse_vm.py;
}).driver
