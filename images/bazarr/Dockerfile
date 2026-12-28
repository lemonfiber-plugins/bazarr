ARG VERSION=v1.6.3-ls378
FROM lscr.io/linuxserver/bazarr:${VERSION}@sha256:80949d78aac6b9b1fb7a242b480e74b0370a80be966fc14bdd2133ecd93098fa
COPY patch.py /tmp/lemonfiber-patch.py
RUN /lsiopy/bin/python3 -I /tmp/lemonfiber-patch.py \
 && rm /tmp/lemonfiber-patch.py
COPY NOTICE.md LICENSE /usr/share/doc/lemonfiber-bazarr/
COPY --chmod=755 start.sh /usr/local/bin/lemonfiber-bazarr
USER 1000:1000
STOPSIGNAL SIGINT
ENTRYPOINT ["/usr/bin/catatonit", "-g", "--", "/usr/local/bin/lemonfiber-bazarr"]
