import http.client
import json
import ssl
import sys
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

endpoint_file, ca_file, port = sys.argv[1], sys.argv[2], int(sys.argv[3])
with open(endpoint_file) as f:
    upstream = f.read().strip()
tls = ssl.create_default_context(cafile=ca_file)


class RedirectRefusal(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


opener = urllib.request.build_opener(
    RedirectRefusal, urllib.request.HTTPSHandler(context=tls)
)


def delta_tool_calls(calls):
    return [
        {"type": "function", **call, "index": index}
        for index, call in enumerate(calls)
    ]


def openai_chunks(completion):
    header = {
        key: completion[key]
        for key in ("id", "created", "model")
        if key in completion
    }
    header["object"] = "chat.completion.chunk"
    choices = []
    for choice in completion.get("choices", []):
        delta = dict(choice.get("message", {}))
        calls = delta.pop("tool_calls", None)
        if calls:
            delta["tool_calls"] = delta_tool_calls(calls)
        choices.append({
            "index": choice.get("index", 0),
            "delta": delta,
            "finish_reason": choice.get("finish_reason"),
        })
    yield {**header, "choices": choices}
    if "usage" in completion:
        yield {**header, "choices": [], "usage": completion["usage"]}


def openai_event_stream(completion):
    events = [f"data: {json.dumps(c)}\n\n" for c in openai_chunks(completion)]
    return "".join(events) + "data: [DONE]\n\n"


def anthropic_block_parts(block):
    kind = block.get("type")
    if kind == "text":
        return {**block, "text": ""}, [
            {"type": "text_delta", "text": block["text"]},
        ]
    if kind == "thinking":
        return {**block, "thinking": "", "signature": ""}, [
            {"type": "thinking_delta", "thinking": block["thinking"]},
            {"type": "signature_delta", "signature": block["signature"]},
        ]
    if "input" in block:
        return {**block, "input": {}}, [
            {"type": "input_json_delta",
             "partial_json": json.dumps(block["input"])},
        ]
    return block, []


def anthropic_events(message):
    usage = message.get("usage", {})
    yield "message_start", {
        "type": "message_start",
        "message": {
            **message,
            "content": [],
            "stop_reason": None,
            "stop_sequence": None,
            "usage": {**usage, "output_tokens": 0},
        },
    }
    for index, block in enumerate(message.get("content", [])):
        start, deltas = anthropic_block_parts(block)
        yield "content_block_start", {
            "type": "content_block_start",
            "index": index,
            "content_block": start,
        }
        for delta in deltas:
            yield "content_block_delta", {
                "type": "content_block_delta",
                "index": index,
                "delta": delta,
            }
        yield "content_block_stop", {
            "type": "content_block_stop",
            "index": index,
        }
    yield "message_delta", {
        "type": "message_delta",
        "delta": {
            "stop_reason": message.get("stop_reason"),
            "stop_sequence": message.get("stop_sequence"),
        },
        "usage": usage,
    }
    yield "message_stop", {"type": "message_stop"}


def anthropic_event_stream(message):
    return "".join(
        f"event: {name}\ndata: {json.dumps(data)}\n\n"
        for name, data in anthropic_events(message)
    )


routes = {
    "/v1/messages": ("/chat/completions", anthropic_event_stream),
}


def fetch(request):
    try:
        with opener.open(request, timeout=600) as response:
            return (
                response.status,
                response.headers.get_content_type(),
                response.read(),
            )
    except urllib.error.HTTPError as error:
        try:
            payload = error.read()
        except (OSError, http.client.HTTPException):
            payload = b""
        return error.code, error.headers.get_content_type(), payload
    except (OSError, http.client.HTTPException) as error:
        payload = json.dumps({"error": str(error)}).encode()
        return 502, "application/json", payload


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        self.relay(None)

    def do_POST(self):
        length = int(self.headers.get("Content-Length", 0))
        self.relay(self.rfile.read(length))

    def authorization(self):
        if "Authorization" in self.headers:
            return self.headers["Authorization"]
        if "x-api-key" in self.headers:
            return "Bearer " + self.headers["x-api-key"]
        return None

    def relay(self, body):
        path = self.path.split("?")[0]
        upstream_path, event_stream = routes.get(
            path, (self.path, openai_event_stream)
        )
        stream = False
        if body:
            request = json.loads(body)
            stream = request.pop("stream", False)
            request.pop("stream_options", None)
            body = json.dumps(request).encode()
        headers = {"Content-Type": "application/json"}
        authorization = self.authorization()
        if authorization:
            headers["Authorization"] = authorization
        upstream_request = urllib.request.Request(
            upstream + upstream_path,
            data=body,
            headers=headers,
            method=self.command,
        )
        status, content_type, payload = fetch(upstream_request)
        if stream and status == 200:
            payload = event_stream(json.loads(payload)).encode()
            content_type = "text/event-stream"
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)


ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
