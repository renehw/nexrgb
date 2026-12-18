# Debian 12: o resultado abre em qualquer sistema com glibc 2.36 ou mais nova.
FROM rust:1.100.1-bookworm@sha256:348bbd81d9ca743b08e1093f830fb4c0460cedbf34e99689bb8f68872a33efd8
# Bibliotecas que o AppImage oficial do OpenRGB espera encontrar no sistema e nem sempre estão lá.
RUN apt-get update -qq && apt-get install -qq --no-install-recommends libusb-1.0-0 libopengl0 libharfbuzz0b patchelf >/dev/null
