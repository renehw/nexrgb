This NexRGB package includes OpenRGB 1.1, a separate program that NexRGB opens to talk to
the lights. It comes from the official files, with no changes to the code.

OpenRGB
  Author:   Adam Honse and contributors
  Website:  https://openrgb.org
  License:  GNU GPL, version 2 or later (text in OpenRGB-GPL-2.0.txt)
  Exact source code for this version (release_1.1, commit 8e16de2):
            https://codeberg.org/OpenRGB/OpenRGB/archive/release_1.1.tar.gz

OpenRGB brings other libraries with it, including Qt 6 (LGPL 3, https://code.qt.io),
hidapi-hotplug (https://codeberg.org/OpenRGB/hidapi-hotplug) and libusb (LGPL 2.1,
https://libusb.info). On Windows, it also brings PawnIOLib (https://pawnio.eu).

In the Linux package, we added three libraries from Debian 12 to it, with no code changes:
libusb, HarfBuzz and libglvnd (libOpenGL). Sources: https://sources.debian.org
