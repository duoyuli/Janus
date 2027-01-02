"""A form with files in it (`multipart/form-data`), as the stand-ins of the chat apps are sent one."""


def form_of(headers, body):
    """What the form `body` holds: each field's words by its name, and each file's name and content by the field's."""
    kind, _, edge = (headers.get("Content-Type") or "").partition("boundary=")
    if not kind.startswith("multipart/form-data"):
        return None, None
    fields, files = {}, {}
    for part in (b"\r\n" + body).split(b"\r\n--" + edge.encode())[1:-1]:
        head, _, content = part.removeprefix(b"\r\n").partition(b"\r\n\r\n")
        of = dict(x.strip().split("=", 1) for x in head.decode().split("\r\n")[0].split(";")[1:])
        name = of["name"].strip('"')
        if "filename" in of:
            files[name] = (of["filename"].strip('"'), content)
        else:
            fields[name] = content.decode()
    return fields, files
