{ pkgs, vicinae }:
pkgs.writeShellApplication {
  name = "dunst-menu";
  text = ''
    declare -A original
    labels=()
    while IFS= read -r line; do
      label=$line
      if [[ "$line" =~ ^#(.*)\ \[[0-9]+,[^]]*\]$ ]]; then
        label=''${BASH_REMATCH[1]}
      fi
      original[$label]=$line
      labels+=("$label")
    done

    choice=$(printf '%s\n' "''${labels[@]}" | ${pkgs.lib.getExe vicinae} dmenu -p dunst)
    printf '%s\n' "''${original[$choice]:-$choice}"
  '';
}
