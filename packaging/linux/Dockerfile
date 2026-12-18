# Debian 12: the result runs on any system with glibc 2.36 or newer.
FROM rust:1.100.1-bookworm@sha256:348bbd81d9ca743b08e1093f830fb4c0460cedbf34e99689bb8f68872a33efd8
# Libraries the official OpenRGB AppImage expects to find on the system, which are not always there.
RUN apt-get update -qq && apt-get install -qq --no-install-recommends libusb-1.0-0 libopengl0 libharfbuzz0b patchelf >/dev/null
