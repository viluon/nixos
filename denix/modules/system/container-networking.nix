{ delib, lib, pkgs, ... }:
delib.module {
  name = "system.containerNetworking";

  options.system.containerNetworking = with delib; {
    enable = boolOption false;
    uplinkInterface = strOption "wlp9s0";
  };

  nixos.ifEnabled = { cfg, ... }:
    let
      dockerBridgeDns = "172.17.0.1";
      dockerSubnet = "172.17.0.0/16";
      minikubeSubnet = "192.168.49.0/24";
      kindSubnet = "172.18.0.0/16";

      forwardRules = [
        "-s ${dockerSubnet} ! -i ${cfg.uplinkInterface} -o virbr0 -j ACCEPT"
        "-s ${minikubeSubnet} ! -i ${cfg.uplinkInterface} -o virbr0 -j ACCEPT"
        "-s ${kindSubnet} ! -i ${cfg.uplinkInterface} -o virbr0 -j ACCEPT"
        "-i virbr0 -m conntrack --ctstate RELATED,ESTABLISHED -j ACCEPT"
      ];
    in
    {
      programs.virt-manager.enable = true;

      virtualisation.libvirtd = {
        enable = true;
        # QEMU 11.1 crashes when it saves an nvme controller whose namespace is a separate device.
        qemu.package = pkgs.qemu_kvm.overrideAttrs (old: {
          patches = old.patches or [ ] ++ [ ./qemu-nvme-snapshot.patch ];
        });
      };

      systemd.services.libvirtd.serviceConfig.TimeoutStopSec = 8;

      services.resolved.settings.Resolve.DNSStubListenerExtra = dockerBridgeDns;

      networking.firewall = {
        extraCommands = lib.mkAfter ''
          iptables -I nixos-fw -d ${dockerBridgeDns} -p udp --dport 53 -j nixos-fw-accept
          iptables -I nixos-fw -d ${dockerBridgeDns} -p tcp --dport 53 -j nixos-fw-accept
        '';
        extraStopCommands = ''
          iptables -D nixos-fw -d ${dockerBridgeDns} -p udp --dport 53 -j nixos-fw-accept || true
          iptables -D nixos-fw -d ${dockerBridgeDns} -p tcp --dport 53 -j nixos-fw-accept || true
        '';
      };

      systemd.services.firewall-virbr0-bypass = {
        description = "Re-insert FORWARD ACCEPT rules above libvirt/docker chains";
        wantedBy = [ "multi-user.target" ];
        after = [ "docker.service" "libvirtd.service" "firewall.service" ];
        requires = [ "firewall.service" ];
        partOf = [ "firewall.service" ];
        serviceConfig = {
          Type = "oneshot";
          RemainAfterExit = true;
        };
        script = ''
          ${lib.concatMapStringsSep "\n" (rule: ''
            ${pkgs.iptables}/bin/iptables -D FORWARD ${rule} 2>/dev/null || true
            ${pkgs.iptables}/bin/iptables -I FORWARD 1 ${rule}
          '') forwardRules}
        '';
        preStop = ''
          ${lib.concatMapStringsSep "\n" (rule: ''
            ${pkgs.iptables}/bin/iptables -D FORWARD ${rule} 2>/dev/null || true
          '') forwardRules}
        '';
      };

      boot.kernel.sysctl = {
        "net.bridge.bridge-nf-call-iptables" = 0;
        "net.bridge.bridge-nf-call-ip6tables" = 0;
      };

      virtualisation.docker = {
        enable = true;
        daemon.settings = {
          dns = [ dockerBridgeDns ];
          features.containerd-snapshotter = true;
        };
      };
    };
}
