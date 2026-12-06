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
  local old=$1 new=$2 out=$3
  if [[ $old == /dev/null ]]; then
    magick "${new}[0]" "$out"
  elif [[ $new == /dev/null ]]; then
    magick "${old}[0]" "$out"
  elif have_same_dimensions "$old" "$new"; then
    magick "${old}[0]" "${new}[0]" \
      \( -clone 0,1 -compose difference -composite -alpha off -level 0,25% \) \
      -compose over -resize x1024 -bordercolor none -border 8 +append "$out"
  else
    magick "${old}[0]" "${new}[0]" -resize x1024 -bordercolor none -border 8 +append "$out"
  fi
}

show_inline() {
  local cols rows wpx hpx
  read -r cols rows wpx hpx < <(perl -e '
    use constant TIOCGWINSZ => 0x5413;
    open my $tty, "<", "/dev/tty" or die;
    ioctl($tty, TIOCGWINSZ, my $ws = "\0" x 8) or die;
    my ($r, $c, $x, $y) = unpack "S4", $ws;
    print "$c $r $x $y\n"')
  ((cols && rows && wpx && hpx)) || return 0
  magick "$1" -resize "${wpx}x$((hpx / 2))>" "$1"
  # Pagers mangle APC escapes and drop colon-form SGR at line breaks, but the colour encodes the image ID.
  kitten icat --unicode-placeholder --transfer-mode=memory --stdin=no --align=left \
    --use-window-size "$cols,$rows,$wpx,$hpx" "$1" |
    perl -0777 -ne '
      open my $tty, ">", "/dev/tty" or die;
      print $tty $& while /\e_G.*?\e\\/gs;
      s/\e_G.*?\e\\//gs;
      tr/\r//d;
      my ($image_colour) = /\e\[38:([\d:]+)m/ or die;
      $image_colour =~ tr/:/;/;
      s/\e\[(?:38:[\d:]+|39)m//g;
      s/^(.+)$/\e[38;${image_colour}m$1\e[39m/mg;
      print'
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
