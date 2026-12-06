is_image() {
  [[ $1 == /dev/null ]] && return
  local mime
  mime=$(file --brief --mime-type "$1")
  [[ $mime == image/* && $mime != image/svg+xml ]]
}

dimensions() {
  magick identify -format '%wx%h' "${1}[0]"
}

have_same_dimensions() {
  [[ $1 != /dev/null && $2 != /dev/null && $(dimensions "$1") == "$(dimensions "$2")" ]]
}

describe() {
  [[ $1 == /dev/null ]] && { echo "(none)"; return; }
  echo "$(magick identify -format '%m' "${1}[0]") $(dimensions "$1"), $(numfmt --to=iec-i --suffix=B "$(stat -c %s "$1")")"
}

writes_to_terminal() {
  [[ -t 1 || ${GIT_PAGER_IN_USE:-} == true ]]
}

can_show_graphics() {
  [[ -n ${KITTY_WINDOW_ID:-} || ${TERM:-} == xterm-kitty ]] || return
  writes_to_terminal || return
  { : >/dev/tty; } 2>/dev/null
}

render_comparison() {
  local old=$1 new=$2 out=$3 height=1024
  if [[ $old == /dev/null ]]; then
    magick "${new}[0]" -resize "x$height>" "$out"
  elif [[ $new == /dev/null ]]; then
    magick "${old}[0]" -resize "x$height>" "$out"
  elif have_same_dimensions "$old" "$new"; then
    magick "${old}[0]" "${new}[0]" \
      \( -clone 0,1 -compose difference -composite -alpha off -level 0,25% \) \
      -compose over -resize "x$height" -bordercolor none -border 8 +append "$out"
  else
    magick "${old}[0]" "${new}[0]" -resize "x$height" -bordercolor none -border 8 +append "$out"
  fi
}

transmit_past_pager() {
  local image=$1 id=$2 cols=$3 rows=$4 chunks i more
  local keys="a=T,U=1,f=100,q=2,i=$id,c=$cols,r=$rows,"
  mapfile -t chunks < <(base64 --wrap=4096 "$image")
  for i in "${!chunks[@]}"; do
    more=$((i + 1 < ${#chunks[@]}))
    printf "\e_G%sm=%d;%s\e\\\\" "$keys" "$more" "${chunks[i]}"
    keys=
  done >/dev/tty
}

print_placeholders() {
  local id=$1 cols=$2 rows=$3 row rest diacritics LC_ALL=C.UTF-8
  local id_as_colour="$((id >> 16 & 255));$((id >> 8 & 255));$((id & 255))"
  mapfile -t diacritics <"$diacritics_file"
  printf -v rest "%$((cols - 1))s" ''
  rest=${rest// /\\U$placeholder_codepoint}
  for ((row = 0; row < rows; row++)); do
    printf "\e[38;2;%sm\\U$placeholder_codepoint\\U${diacritics[row]}\\U${diacritics[0]}$rest\e[39m\n" "$id_as_colour"
  done
}

show_inline() {
  local image=$1 term_rows term_cols max_rows width height cols rows id
  local cell_height_per_width=2
  read -r term_rows term_cols < <(stty size </dev/tty)
  max_rows=$((term_rows / 2))
  ((max_rows && term_cols)) || return 0
  read -r width height < <(magick identify -format '%w %h' "$image")
  cols=$(((max_rows * cell_height_per_width * width + height - 1) / height))
  ((cols > term_cols)) && cols=$term_cols
  rows=$(((cols * height + cell_height_per_width * width - 1) / (cell_height_per_width * width)))
  id=$(((RANDOM << 9 ^ RANDOM) | 1))
  transmit_past_pager "$image" "$id" "$cols" "$rows"
  print_placeholders "$id" "$cols" "$rows"
}

diff_images() {
  local path=$1 old=$2 new=$5
  if writes_to_terminal; then
    printf '\e[1m%s\e[0m --- image\n' "$path"
  else
    printf '%s --- image\n' "$path"
  fi
  printf 'old: %s\nnew: %s\n' "$(describe "$old")" "$(describe "$new")"
  if have_same_dimensions "$old" "$new"; then
    local psnr
    psnr=$(magick compare -metric PSNR "${old}[0]" "${new}[0]" null: 2>&1 >/dev/null) || true
    if [[ $psnr =~ ^[0-9.]+ ]]; then
      printf 'PSNR: %.1f dB\n' "${BASH_REMATCH[0]}"
    fi
  fi
  if can_show_graphics; then
    workdir=$(mktemp -d)
    trap 'rm -rf "$workdir"' EXIT
    render_comparison "$old" "$new" "$workdir/comparison.png"
    show_inline "$workdir/comparison.png" || echo "(preview failed)"
  fi
  echo
}

if (($# == 7)) && is_image "$2" && is_image "$5"; then
  diff_images "$@"
else
  exec difft "${difft_options[@]}" "$@"
fi
