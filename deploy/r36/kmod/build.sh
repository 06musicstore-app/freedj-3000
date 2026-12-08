#!/bin/sh
# Build USB-network modules for Dan's R36 kernel (5.10.160-ge8de3988c23f-dirty)
# from Rockchip's develop-5.10 at its last 5.10.160 commit, with the device's
# own /proc/config.gz.  Runs inside the opendeck-cross-r36 image.
set -e
cd /k/linux
export ARCH=arm64 CROSS_COMPILE=aarch64-linux-gnu-
cp /k/config .config
./scripts/config --disable LOCALVERSION_AUTO --set-str LOCALVERSION "-ge8de3988c23f-dirty" \
  --module USB_USBNET --module USB_NET_AX88179_178A --module USB_NET_CDCETHER \
  --module USB_NET_CDC_NCM --module USB_NET_AX8817X --module MT7601U
make -s olddefconfig
touch .scmversion
make -s -j"$(nproc)" modules_prepare
echo "release: $(make -s kernelrelease)"
make -s -j"$(nproc)" M=drivers/net/usb modules
make -s -j"$(nproc)" M=drivers/net/wireless/mediatek/mt7601u modules
mkdir -p /k/out && cp drivers/net/usb/usbnet.ko drivers/net/usb/ax88179_178a.ko drivers/net/usb/cdc_ether.ko \
  drivers/net/usb/cdc_ncm.ko drivers/net/usb/asix.ko drivers/net/wireless/mediatek/mt7601u/mt7601u.ko /k/out/ 2>/dev/null || true
ls -la /k/out
