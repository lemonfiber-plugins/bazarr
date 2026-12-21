ARG VERSION=v1.6.3-ls377
FROM lscr.io/linuxserver/bazarr:${VERSION}@sha256:eadd15749fabef3d6a8e4c65488bf71ee4df82e16c8bc7a030abedb0078d3fdb
COPY patch.py /tmp/lemonfiber-patch.py
RUN /lsiopy/bin/python3 -I /tmp/lemonfiber-patch.py \
 && rm /tmp/lemonfiber-patch.py
COPY NOTICE.md LICENSE /usr/share/doc/lemonfiber-bazarr/
COPY --chmod=755 start.sh /usr/local/bin/lemonfiber-bazarr
USER 1000:1000
STOPSIGNAL SIGINT
ENTRYPOINT ["/usr/bin/catatonit", "-g", "--", "/usr/local/bin/lemonfiber-bazarr"]
