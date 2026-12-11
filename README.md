Partition with

```sh
sudo -E `which nix` --extra-experimental-features 'nix-command flakes' run -vL github:nix-community/disko/latest -- --flake .#nixluon --mode destroy,format,mount
```

Install with

```sh
sudo -E `which nix` --extra-experimental-features 'nix-command flakes' run -vL github:nix-community/disko/latest#disko-install -- --flake .#nixluon --disk main <path/to/disk>
```

Build with

```sh
nice -n 19 ionice -c 3 nix build .#nixosConfigurations.$(hostname).config.system.build.toplevel
```

Update with

```sh
sudo nice -n 19 ionice -c 3 nixos-rebuild switch --flake .
```

### Secrets

Run the commands as your user on a device in the scope of the secret.
sops uses `sudo` to read the age key of the device.
NixOS makes this post-quantum key (`/var/lib/sops-nix/key.txt`) when the device starts or switches the first time.

To add a device, get its public key on the new device and copy the file:

```sh
sudo sed -n 's/^# public key: //p' /var/lib/sops-nix/key.txt > nixluon.pub
```

Do this procedure on a device that is in each scope of the new device that has secrets:

```sh
just onboard nixluon ./nixluon.pub
just onboard server ./server.pub shared servers
```

If you do not give scopes, the scopes are `shared` and `<device>`.

To remove a device:

1. Remove the secrets of each scope that has only this device.
2. Do this step on a different device that is in each other scope of the removed device that has secrets:

   ```sh
   just offboard
   ```

3. Change each real credential that was in the scopes of the removed device.

To install a device again, keep its age key.
If the age key changes, remove the device, add it again, and then add its removed secrets again.

To add a secret:

```sh
just add-secret shared wifi-home < value.txt
```

The secret is all of the input. This includes the last newline.

To change a secret:

```sh
just secret shared wifi-home
```

To remove a secret:

```sh
just remove-secret
```

To use a secret in Nix, use `config.sops.secrets."shared/wifi-home".path`.
The VM variant does not install secrets.

### panic at the disko

`disko-install` may fail with
```
setting up /etc...
/nix/var/nix/profiles/system/sw/bin/bash: line 10: mount: command not found
disko-install failed
```
particularly if you're not already on NixOS.
There's [a Discourse thread](https://discourse.nixos.org/t/nixos-install-mount-command-not-found/59197) about the problem.

TL;DR:
```bash
# mount the (existing) system via just disko
sudo -E `which nix` --extra-experimental-features 'nix-command flakes' run -vL github:nix-community/disko/latest -- --flake .#nixluon --mode mount
# run disko-install in dry run mode to get the system path
sudo -E `which nix` --extra-experimental-features 'nix-command flakes' run -vL github:nix-community/disko/latest#disko-install -- --flake .#nixluon --disk main /dev/sda --dry-run
# grab a nixos-install via comma
, -s nixos-install
# remember where it is
which nixos-install
# go superuser (sudo alone won't work, nix-env won't be found)
sudo su -
# fix path
export PATH="$PATH:/nix/var/nix/profiles/system/sw/bin"
# install (see previous steps for the paths)
<path/to/nixos-install> --system <path/to/system> --root '/mnt/'
```

### inspiration

- [nixos.asia](https://nixos.asia/en/configuration-as-flake)
- [flake.parts](https://flake.parts/module-arguments)
- [rxyhn/yuki](https://github.com/rxyhn/yuki/blob/2fcbd0c1cde5fcd6e2236b0aa90c72629dbb3740/flake.nix)
- the [NixOS & Flakes book](https://nixos-and-flakes.thiscute.world/nixos-with-flakes/nixos-flake-configuration-explained)
- [felschr/nixos-config](https://github.com/felschr/nixos-config)
- [kaleocheng/nix-dots](https://github.com/kaleocheng/nix-dots)
- [Flake-parts: writing custom flake modules](https://www.vtimofeenko.com/posts/flake-parts-writing-custom-flake-modules/)
