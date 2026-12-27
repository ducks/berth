{ pkgs, berth }:
pkgs.testers.runNixOSTest {
  name = "berth-compatibility";
  nodes.machine = { ... }: {
    virtualisation.memorySize = 2048;
    virtualisation.cores = 2;
    virtualisation.vlans = [];
    users.users.developer.isNormalUser = true;
    environment.systemPackages = [ berth ];
  };
  testScript = ''
    import json
    machine.start()
    machine.wait_for_unit("multi-user.target")

    def user(command):
        return machine.succeed("su - developer -c '" + command + "'", timeout=240)

    user("berth new lab --nodes 3")
    user("cd lab && berth doctor")
    report = json.loads(user("cd lab && berth bench --runs 1 --json"))
    assert report["passed"] and report["nodes"] == 3, report
    user("test ! -e lab/.berth/nodes")
    user("cd lab && berth up --network-only")
    try:
        user("cd lab && berth exec -- fdev query")
        assert not user("cd lab && berth exec -- ip route show default").strip()
    finally:
        user("cd lab && berth down --volumes")
    user("test ! -e lab/.berth/nodes")
  '';
}
