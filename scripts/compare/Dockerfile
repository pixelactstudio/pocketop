# The tools of `measure.mjs` that run in a terminal. Netdata and Beszel use their own images.
FROM archlinux:base-20261220.0.641360
RUN pacman -Syu --noconfirm btop htop atop python && pacman -Scc --noconfirm
# Arch gives btop rights that the others do not have, and it cannot start here with them.
RUN setcap -r /usr/bin/btop
RUN python -m venv /opt/glances && /opt/glances/bin/pip install --no-cache-dir glances==5.0.1
# Arch has an older bottom than the newest release.
ADD --checksum=sha256:7e0b3307950d458a97dd0a764a1c9a9427d61eb43d8e314e092059149f325b16 \
  https://github.com/ClementTsang/bottom/releases/download/0.16.1/bottom_x86_64-unknown-linux-gnu.tar.gz /tmp/bottom.tar.gz
RUN tar -xzf /tmp/bottom.tar.gz -C /usr/local/bin btm && rm /tmp/bottom.tar.gz
# The script asks for root when it needs it.
USER nobody
HEALTHCHECK NONE
