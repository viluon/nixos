{ config, delib, host, inputs, lib, pkgs, ... }:
let
  themeName = "nix-flame";

  stylixScript = import "${inputs.stylix}/modules/plymouth/theme-script.nix" {
    inherit lib;
    cfg.logoAnimated = false;
    colors = config.lib.stylix.colors;
  };

  python = pkgs.python3.withPackages (p: [ p.moderngl p.numpy p.pillow ]);

  theme = pkgs.runCommand "plymouth-theme-${themeName}" { nativeBuildInputs = [ python pkgs.pngquant ]; } ''
    export EGL_PLATFORM=surfaceless
    export __EGL_VENDOR_LIBRARY_FILENAMES=${pkgs.mesa}/share/glvnd/egl_vendor.d/50_mesa.json
    export LP_NUM_THREADS=$NIX_BUILD_CORES
    export LD_LIBRARY_PATH=${lib.makeLibraryPath [ pkgs.libglvnd pkgs.mesa ]}

    themeDir=$out/share/plymouth/themes/${themeName}
    mkdir -p $themeDir

    python ${./boot-animation}/render.py $themeDir
    printf '%s\0' $themeDir/*.png | xargs -0 -n 1 -P $NIX_BUILD_CORES pngquant --force --ext .png --speed 1
    python -c "from PIL import Image; Image.new('RGBA', (1, 1)).save('$themeDir/logo.png')"

    cat $themeDir/frames.script ${stylixScript} ${./boot-animation/animation.script} > $themeDir/${themeName}.script
    rm $themeDir/frames.script

    cat > $themeDir/${themeName}.plymouth <<EOF
    [Plymouth Theme]
    Name=Nix Flame
    ModuleName=script

    [script]
    ImageDir=$themeDir
    ScriptFile=$themeDir/${themeName}.script
    EOF
  '';
in
delib.module {
  name = "system.bootAnimation";

  options = delib.singleEnableOption host.isLaptop;

  nixos.ifEnabled = {
    stylix.targets.plymouth.enable = false;
    boot.plymouth = {
      theme = themeName;
      themePackages = [ theme ];
    };
  };
}
