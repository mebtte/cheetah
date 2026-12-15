![Cheetah logo](web/public/cheetah-favicon.png)

# Cheetah

Cheetah is a speed test service for self-hosting.

![screenshot](./screenshot.png)

## Deployment

Download the archive for your operating system and CPU architecture from [GitHub Releases](https://github.com/mebtte/cheetah/releases), extract it and run the command:

```sh
./cheetah
```

Cheetah listens on `8080` by default, and you can view it on the browser.

### Docker Compose

```yaml
services:
  cheetah:
    image: mebtte/cheetah:latest
    ports:
      - "8080:8080"
    restart: unless-stopped
```

### Docker

```sh
docker run -d --name cheetah --restart unless-stopped -p 8080:8080 mebtte/cheetah:latest
```

## Usage

Run `cheetah -h` to list the available options.

```text
Cheetah is a speed test service for self-hosting.

Usage: cheetah [OPTIONS]

Options:
      --port <PORT>
          Port to listen on. Use 0 to select a free port [env: CHEETAH_PORT=] [default: 8080]
      --base-path <BASE_PATH>
          URL path prefix for the page, assets and API [env: CHEETAH_BASE_PATH=] [default: /]
      --title <TITLE>
          Custom browser tab title, displayed as "TITLE - cheetah" [env: CHEETAH_TITLE=]
      --trusted-proxy <TRUSTED_PROXY>
          Trusted proxy IP, CIDR, IPv4 pattern or * for any peer. Repeat or separate entries with commas [env: CHEETAH_TRUSTED_PROXY=]
      --proxy-protocol
          Require PROXY protocol v1 or v2 from a trusted proxy on every connection [env: CHEETAH_PROXY_PROTOCOL=]
      --ipinfo-api-key <IPINFO_API_KEY>
          Token for online IPinfo Lite lookup [env: CHEETAH_IPINFO_API_KEY]
      --basic-auth <USER:PASSWORD>
          HTTP Basic authentication credentials [env: CHEETAH_BASIC_AUTH]
  -h, --help
          Print help
  -V, --version
          Print version
```

## License

cheetah is licensed under the GNU General Public License version 3 only (GPL-3.0-only). [License text](LICENSE)

The bundled IPinfo Lite database is licensed under Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0). [Third-party notices](THIRD_PARTY_NOTICES.md)
