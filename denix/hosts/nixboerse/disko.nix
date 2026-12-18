{ pkgs, ... }:
let
  disk = "/dev/disk/by-id/nvme-SAMSUNG_MZVL21T0HCLR-00BL7_S64PNX0T401490";
  keptPartitions = 3;
  minFreeGiB = 200;
in
{
  disko.devices.disk.main = {
    type = "disk";
    device = disk;
    destroy = false;

    # sgdisk start "0" picks the largest free block, so it must follow the kept partitions.
    preCreateHook = ''
      if ! ${pkgs.util-linux}/bin/sfdisk --json "${disk}" | ${pkgs.jq}/bin/jq -e \
        --arg disk "${disk}" --argjson count ${toString keptPartitions} --argjson min ${toString (minFreeGiB * 1024 * 1024 * 2)} '
          .partitiontable as $table |
          ($table.partitions | sort_by(.start)) as $parts |
          ($parts | map(.start + .size)) as $ends |
          ($table.lastlba + 1 - $ends[-1]) as $tail |
          $table.label == "gpt" and $table.sectorsize == 512 and
          ($parts | map(.node)) == [range(1; $count + 1) | "\($disk)-part\(.)"] and
          $tail >= $min and
          all(range(0; $parts | length); ($parts[.].start - ([$table.firstlba] + $ends)[.]) < $tail)
        ' >/dev/null; then
        echo "nixboerse disko: expected only kept partitions 1-${toString keptPartitions}, followed by the largest free block of at least ${toString minFreeGiB} GiB" >&2
        exit 1
      fi
    '';

    content = {
      type = "gpt";
      partitions = {
        ESP = {
          _index = keptPartitions + 1;
          label = "nixboerse-ESP";
          priority = 1;
          size = "4G";
          type = "EF00";
          content = {
            type = "filesystem";
            format = "vfat";
            mountpoint = "/boot";
            mountOptions = [ "fmask=0077" "dmask=0077" ];
          };
        };
        cryptroot = {
          _index = keptPartitions + 2;
          label = "nixboerse-cryptroot";
          size = "100%";
          content = {
            type = "luks";
            name = "cryptroot";
            settings.allowDiscards = true;
            content = {
              type = "btrfs";
              extraArgs = [ "-f" "--label" "nixboerse" ];
              subvolumes = {
                "/@" = {
                  mountpoint = "/";
                  mountOptions = [ "compress=zstd:8" ];
                };
                "/@home" = {
                  mountpoint = "/home";
                  mountOptions = [ "compress=zstd:8" ];
                };
                "/@nix" = {
                  mountpoint = "/nix";
                  mountOptions = [ "compress=zstd:8" "noatime" ];
                };
              };
            };
          };
        };
      };
    };
  };
}
