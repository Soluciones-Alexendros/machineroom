#!/usr/bin/env bash
set -euo pipefail

source_dir=${1:?expected verified payload directory}
package_root=${2:?expected makepkg staging directory}
package_name=${3:-machineroom}
destination="$package_root/usr/lib/machineroom/runtime"

install -d "$destination"
cp -a --no-preserve=ownership "$source_dir/." "$destination/"
install -d "$package_root/usr/bin" "$package_root/usr/share"
ln -sT "../lib/machineroom/runtime" "$package_root/usr/share/machineroom"
for command in mr mr-mcp machineroom-install; do
  payload_path=$command
  if [[ "$command" != machineroom-install ]]; then
    payload_path="bin/$command"
  fi
  test -x "$destination/$payload_path"
  ln -s "../lib/machineroom/runtime/$payload_path" "$package_root/usr/bin/$command"
done

arch="$source_dir/packaging/arch"
install -Dm0644 "$source_dir/LICENSE" "$package_root/usr/share/licenses/$package_name/LICENSE"
install -Dm0644 "$arch/90-machineroom-doctor.hook" "$package_root/usr/share/libalpm/hooks/90-machineroom-doctor.hook"
for extension in service path timer; do
  unit="machineroom-doctor.$extension"
  install -Dm0644 "$arch/$unit" "$package_root/usr/lib/systemd/user/$unit"
done
install -Dm0755 "$arch/doctor.sh" "$package_root/usr/lib/machineroom/doctor"
