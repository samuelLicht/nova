import pytest
from fastapi.testclient import TestClient
from starlette.websockets import WebSocketDisconnect

from nova_voice import SERVICE_NAME
from nova_voice.app import create_app

TOKEN = "a" * 64
AUTH = {"Authorization": f"Bearer {TOKEN}"}


@pytest.fixture
def client() -> TestClient:
    return TestClient(create_app(TOKEN), base_url="http://127.0.0.1")


def test_health_with_token(client: TestClient) -> None:
    response = client.get("/health", headers=AUTH)
    assert response.status_code == 200
    assert response.json()["service"] == SERVICE_NAME


def test_health_rejects_missing_or_wrong_token(client: TestClient) -> None:
    assert client.get("/health").status_code == 401
    assert client.get("/health", headers={"Authorization": "Bearer otro"}).status_code == 401
    assert client.get("/health", headers={"Authorization": TOKEN}).status_code == 401


def test_rejects_browser_origin(client: TestClient) -> None:
    headers = {**AUTH, "Origin": "https://pagina-cualquiera.com"}
    assert client.get("/health", headers=headers).status_code == 403


def test_rejects_foreign_host() -> None:
    client = TestClient(create_app(TOKEN), base_url="http://evil.example")
    assert client.get("/health", headers=AUTH).status_code == 400


def test_no_public_docs(client: TestClient) -> None:
    assert client.get("/docs").status_code == 404
    assert client.get("/openapi.json").status_code == 404


def test_short_token_refused() -> None:
    with pytest.raises(ValueError):
        create_app("corto")


def test_websocket_ping_and_status(client: TestClient) -> None:
    with client.websocket_connect("ws://127.0.0.1/ws", headers=AUTH) as ws:
        ws.send_json({"type": "ping", "id": 1})
        assert ws.receive_json() == {"type": "pong", "id": 1}
        ws.send_json({"type": "status", "id": 2})
        reply = ws.receive_json()
        assert reply["type"] == "status"
        assert reply["listening"] is False
        ws.send_json({"type": "inventado", "id": 3})
        assert ws.receive_json()["type"] == "error"
        ws.send_json(["sin", "tipo"])
        assert ws.receive_json()["type"] == "error"


def test_websocket_requires_token(client: TestClient) -> None:
    with pytest.raises(WebSocketDisconnect):
        with client.websocket_connect("ws://127.0.0.1/ws") as ws:
            ws.receive_json()


def test_websocket_rejects_origin(client: TestClient) -> None:
    headers = {**AUTH, "Origin": "https://x.com"}
    with pytest.raises(WebSocketDisconnect):
        with client.websocket_connect("ws://127.0.0.1/ws", headers=headers) as ws:
            ws.receive_json()
