{ config, delib, host, niri, pkgs, ... }@moduleArgs:
let
  helperArgs = moduleArgs // { hostname = config.networking.hostName; };
in
delib.module {
  name = "desktop.niri";

  options.desktop.niri = with delib; {
    enable = boolOption host.isLaptop;
    terminalDirectory = strOption "~/nixos";
  };

  nixos.ifEnabled = {
    nixpkgs.overlays = [ niri.overlays.niri ];

    programs.niri = {
      enable = true;
      package = pkgs.removeDebugInfoReferences (pkgs.tuneRustPackage { optLevel = "3"; } pkgs.niri-unstable);
    };

    environment.systemPackages = with pkgs; [
      (import ./niri/idea-terminals.nix helperArgs)
      ddcutil
      grim
      libsecret
      networkmanagerapplet
      pavucontrol
      playerctl
      screencast
      slurp
      swaybg
      wireplumber
      wl-clipboard
      wlogout
      (pkgs.writeShellApplication {
        name = "lock";
        runtimeInputs = with pkgs; [
          procps
          hyprlock
        ];
        text = "pidof hyprlock || hyprlock";
      })
    ];

    hardware.i2c.enable = true;
    fonts.packages = [ pkgs.maple-mono.NF-CN ];
    security.pam.services.hyprlock = {
      enable = true;
      fprintAuth = false;
    };
    systemd.user.services.niri-flake-polkit.enable = false;

    home-manager.sharedModules = [
      (
        { config, lib, pkgs, ... }@moduleArgs:
        {
          programs.niri.settings = import ./niri/niri-config.nix moduleArgs;

          programs.btop = {
            enable = true;
            package = pkgs.btop-cuda;
            settings = {
              freq_mode = "range";
              io_mode = true;
            };
          };

          programs.vicinae =
            let
              extensionNames = builtins.attrNames (
                lib.filterAttrs (_: type: type == "directory") (builtins.readDir ./niri/vicinae-extensions)
              );
              mkLocalExtension = name: config.lib.vicinae.mkExtension {
                inherit name;
                src = ./niri/vicinae-extensions/${name};
              };
            in
            {
              enable = true;
              package = pkgs.vicinae.override { withLocalAI = false; };
              systemd.enable = true;
              settings.keybinds.toggle-action-panel = "control+.";
              extensions = builtins.map mkLocalExtension extensionNames;
            };

          programs.hyprlock = {
            enable = true;
            settings = import ./niri/hyprlock-config.nix moduleArgs;
          };

          programs.waybar = {
            enable = true;
            systemd.enable = true;
            settings = import ./niri/waybar-config.nix moduleArgs;
            style = builtins.readFile ./niri/waybar.css;
          };

          services.gnome-keyring.enable = true;

          services.dunst = {
            enable = true;
            settings.global = {
              corner_radius = 8;
              dmenu = lib.getExe (import ./niri/dunst-menu.nix {
                inherit pkgs;
                vicinae = config.programs.vicinae.package;
              });
              follow = "mouse";
              gap_size = 12;
              history_length = 5000;
              mouse_left_click = "do_action,open_url,close_current";
              mouse_middle_click = "context";
              mouse_right_click = "close_current";
              timeout = 0;
            };
          };

          systemd.user.services.dunst.Service = {
            Restart = "on-failure";
            RestartSec = 1;
          };

          systemd.user.services.swaybg = {
            Unit = {
              Description = "Wallpaper";
              After = [ "graphical-session.target" ];
              PartOf = [ "graphical-session.target" ];
            };

            Service = {
              ExecStart = "${lib.getExe pkgs.swaybg} --image ${config.stylix.image} --mode fill";
              Restart = "on-failure";
              RestartSec = 1;
            };

            Install.WantedBy = [ "graphical-session.target" ];
          };

          systemd.user.services.polkit-gnome-authentication-agent-1 = {
            Unit = {
              Description = "polkit-gnome-authentication-agent-1";
              After = [ "graphical-session.target" ];
              Wants = [ "graphical-session.target" ];
            };

            Service = {
              Type = "simple";
              ExecStart = "${pkgs.polkit_gnome}/libexec/polkit-gnome-authentication-agent-1";
              Restart = "on-failure";
              RestartSec = 1;
              TimeoutStopSec = 10;
            };

            Install.WantedBy = [ "graphical-session.target" ];
          };
        }
      )
    ];
  };
}
