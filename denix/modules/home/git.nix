{ delib
, host
, lib
, pkgs
, ...
}:
let
  diffsImagesInline = host.isLaptop;
  kittyImagePlaceholder = "10EEEE";
  difftOptions.override = "*.mill:Scala";
  rowColumnDiacritics = pkgs.runCommand "rowcolumn-diacritics" { } ''
    grep -o '^[0-9A-F]\+' ${pkgs.kitty.src}/gen/rowcolumn-diacritics.txt >$out
  '';
  diffDispatch = pkgs.writeShellApplication {
    name = "git-diff-dispatch";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.difftastic
      pkgs.file
      pkgs.imagemagick
    ];
    text = ''
      difft_options=(${lib.escapeShellArgs (lib.cli.toCommandLineGNU { } difftOptions)})
      placeholder_codepoint=${kittyImagePlaceholder}
      diacritics_file=${rowColumnDiacritics}
      ${builtins.readFile ./git-diff-dispatch.sh}
    '';
  };
in
delib.module {
  name = "home.git";

  home.always = {
    programs.difftastic = {
      enable = true;
      git = {
        enable = true;
        mode = if diffsImagesInline then "difftool" else "both";
      };
      options = difftOptions;
    };

    programs.git = {
      enable = true;
      lfs.enable = true;
      settings = {
        push.autoSetupRemote = true;
      } // lib.optionalAttrs diffsImagesInline {
        core.pager = "LESSUTFCHARDEF=${kittyImagePlaceholder}:p less";
        diff.external = lib.getExe diffDispatch;
      };
      signing.signByDefault = true;
    };

    programs.mergiraf = {
      enable = true;
      enableGitIntegration = true;
    };
  };
}
