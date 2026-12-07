{ pkgs }:
pkgs.writeShellApplication {
  name = "grd";
  runtimeInputs = [ pkgs.git ];
  text = ''
    shopt -s extglob

    show_pair() {
      local old=$1 new=$2 replayed
      if replayed=$(git merge-tree --write-tree --merge-base "$new^" "$old^" "$new" 2>/dev/null); then
        git --no-pager diff --ext-diff "$old" "$replayed"
      else
        git --no-pager range-diff --creation-factor=100 "$old^!" "$new^!"
      fi
    }

    range_difft() {
      git --no-pager range-diff --no-patch "$@" | while IFS= read -r header; do
        echo "$header"
        read -r _ old status _ new _ <<< "''${header//$'\e'\[*([0-9;])m/}"
        if [[ $status == "!" ]]; then
          show_pair "$old" "$new"
        fi
      done
    }

    (($#)) || set -- '@{u}...@'

    if [[ -t 1 ]]; then
      export GIT_PAGER_IN_USE=true
      range_difft "$@" | eval "$(git var GIT_PAGER)"
    else
      range_difft "$@"
    fi
  '';
}
