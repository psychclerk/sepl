## Minimal blocking HTTP + WebSocket (RFC 6455) server for sepl --web.
## Text frames only; single browser client; no dependencies beyond stdlib.

import std/[net, strutils, base64]

type
  WsServer* = ref object
    listener*: Socket
    client*: Socket          # the WebSocket connection once upgraded
    port*: int

proc recvExact*(c: Socket, n: int): string =
  result = newString(n)
  var got = 0
  while got < n:
    let r = recv(c, addr result[got], n - got)
    if r <= 0:
      raise newException(CatchableError, "socket closed")
    inc(got, r)

proc recvHttpHeaders(c: Socket): string =
  result = ""
  var ch: char
  while true:
    let r = recv(c, addr ch, 1)
    if r <= 0:
      raise newException(CatchableError, "socket closed")
    result.add(ch)
    if result.len >= 4 and result[^4 .. ^1] == "\r\n\r\n":
      break
    if result.len > 65536:
      break

proc headerValue(headers: string, name: string): string =
  for line in headers.split("\r\n"):
    let p = line.find(":")
    if p > 0 and line[0 ..< p].toLowerAscii() == name.toLowerAscii():
      return line[p + 1 .. ^1].strip()
  return ""


proc rotl32(x: uint32, n: int): uint32 =
  (x shl uint32(n)) or (x shr uint32(32 - n))

proc sha1Digest(data: string): array[20, uint8] =
  ## minimal SHA-1 (RFC 3174)
  var h: array[5, uint32] = [0x67452301'u32, 0xEFCDAB89'u32, 0x98BADCFE'u32,
                             0x10325476'u32, 0xC3D2E1F0'u32]
  var msg = data
  let bitLen = uint64(data.len) * 8
  msg.add(chr(0x80))
  while msg.len mod 64 != 56:
    msg.add(chr(0))
  for shift in countdown(56, 0, 8):
    msg.add(chr(int((bitLen shr uint64(shift)) and 0xFF)))
  var w: array[80, uint32]
  var off = 0
  while off < msg.len:
    for i in 0 ..< 16:
      w[i] = (uint32(ord(msg[off + i * 4])) shl 24) or
             (uint32(ord(msg[off + i * 4 + 1])) shl 16) or
             (uint32(ord(msg[off + i * 4 + 2])) shl 8) or
             uint32(ord(msg[off + i * 4 + 3]))
    for i in 16 ..< 80:
      w[i] = rotl32(w[i - 3] xor w[i - 8] xor w[i - 14] xor w[i - 16], 1)
    var a = h[0]
    var b = h[1]
    var c = h[2]
    var d = h[3]
    var e = h[4]
    for i in 0 ..< 80:
      var f: uint32
      var k: uint32
      if i < 20:
        f = (b and c) or ((not b) and d)
        k = 0x5A827999'u32
      elif i < 40:
        f = b xor c xor d
        k = 0x6ED9EBA1'u32
      elif i < 60:
        f = (b and c) or (b and d) or (c and d)
        k = 0x8F1BBCDC'u32
      else:
        f = b xor c xor d
        k = 0xCA62C1D6'u32
      let tmp = rotl32(a, 5) + f + e + k + w[i]
      e = d
      d = c
      c = rotl32(b, 30)
      b = a
      a = tmp
    h[0] = h[0] + a
    h[1] = h[1] + b
    h[2] = h[2] + c
    h[3] = h[3] + d
    h[4] = h[4] + e
    off += 64
  for i in 0 ..< 5:
    result[i * 4] = uint8((h[i] shr 24) and 0xFF)
    result[i * 4 + 1] = uint8((h[i] shr 16) and 0xFF)
    result[i * 4 + 2] = uint8((h[i] shr 8) and 0xFF)
    result[i * 4 + 3] = uint8(h[i] and 0xFF)

proc wsAcceptKey(key: string): string =
  const GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
  let digest = sha1Digest(key & GUID)
  var raw = ""
  for b in digest:
    raw.add(chr(b))
  encode(raw)


proc sendFrameText*(c: Socket, payload: string) =
  var frame: string
  frame.add(chr(0x81))       # FIN + text
  let n = payload.len
  if n < 126:
    frame.add(chr(n))
  elif n < 65536:
    frame.add(chr(126))
    frame.add(chr((n shr 8) and 0xFF))
    frame.add(chr(n and 0xFF))
  else:
    frame.add(chr(127))
    for shift in countdown(56, 0, 8):
      frame.add(chr((int64(n) shr shift) and 0xFF))
  frame.add(payload)
  try:
    send(c, frame)
  except CatchableError:
    raise newException(CatchableError, "socket closed")

proc wsReadFrameRaw(c: Socket): tuple[opcode: int, data: string, fin: bool] =
  let h = recvExact(c, 2)
  let b0 = ord(h[0])
  let b1 = ord(h[1])
  let fin = (b0 and 0x80) != 0
  let opcode = b0 and 0x0F
  let masked = (b1 and 0x80) != 0
  var len = int64(b1 and 0x7F)
  if len == 126:
    let e = recvExact(c, 2)
    len = (int64(ord(e[0])) shl 8) or int64(ord(e[1]))
  elif len == 127:
    let e = recvExact(c, 8)
    len = 0
    for i in 0 ..< 8:
      len = (len shl 8) or int64(ord(e[i]))
  var mask: array[4, char]
  if masked:
    let m = recvExact(c, 4)
    for i in 0 ..< 4:
      mask[i] = m[i]
  var data = ""
  if len > 0:
    data = recvExact(c, int(len))
  if masked:
    for i in 0 ..< data.len:
      data[i] = chr(ord(data[i]) xor ord(mask[i mod 4]))
  result = (opcode, data, fin)

proc wsReadFrame(c: Socket): tuple[opcode: int, data: string] =
  var (opcode, data, fin) = wsReadFrameRaw(c)
  while not fin:
    let (op2, data2, fin2) = wsReadFrameRaw(c)
    data.add(data2)
    fin = fin2
    if op2 != 0:
      opcode = op2
  result = (opcode, data)

proc wsSendClose*(c: Socket) =
  var frame: string
  frame.add(chr(0x88))
  frame.add(chr(0))
  send(c, frame)

proc serveUntilUpgrade*(srv: WsServer, pageHtml: string) =
  ## accept connections; serve the page for plain GETs; return after the
  ## WebSocket handshake completes
  while true:
    var c: Socket
    srv.listener.accept(c)
    when defined(SEPLDBG):
      stderr.writeLine("websock: accepted a connection")
      flushFile(stderr)
    try:
      let req = recvHttpHeaders(c)
      when defined(SEPLDBG):
        stderr.writeLine("websock: request: " & req.split("\r\n")[0])
        flushFile(stderr)
      let firstLine = req.split("\r\n")[0]
      if headerValue(req, "Upgrade").toLowerAscii() == "websocket":
        discard headerValue(req, "Host")
        let key = headerValue(req, "Sec-WebSocket-Key")
        let accept = wsAcceptKey(key)
        let resp = "HTTP/1.1 101 Switching Protocols\r\n" &
                   "Upgrade: websocket\r\n" &
                   "Connection: Upgrade\r\n" &
                   "Sec-WebSocket-Accept: " & accept & "\r\n\r\n"
        send(c, resp)
        srv.client = c
        when defined(SEPLDBG):
          stderr.writeLine("websock: upgrade complete")
          flushFile(stderr)
        return
      var path = "/"
      let parts = firstLine.split(" ")
      if parts.len >= 2:
        path = parts[1]
      if path.startsWith("/ws"):
        # ws request without upgrade headers: refuse
        send(c, "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
        c.close()
        continue
      let body = pageHtml
      let resp = "HTTP/1.1 200 OK\r\n" &
                 "Content-Type: text/html; charset=utf-8\r\n" &
                 "Content-Length: " & $body.len & "\r\n" &
                 "Cache-Control: no-store\r\n" &
                 "Connection: close\r\n\r\n" & body
      send(c, resp)
      c.close()
    except CatchableError as e:
      when defined(SEPLDBG):
        stderr.writeLine("websock: error: " & e.msg)
        flushFile(stderr)
      try: c.close()
      except CatchableError: discard

proc openWsServer*(port: int): WsServer =
  let srv = WsServer(port: port)
  srv.listener = newSocket()
  srv.listener.setSockOpt(OptReuseAddr, true)
  srv.listener.bindAddr(Port(port), "127.0.0.1")
  srv.listener.listen()
  srv

proc wsRecvMsg*(srv: WsServer): string =
  ## one text message; raises on disconnect; answers pings internally
  while true:
    let (opcode, data) = wsReadFrame(srv.client)
    case opcode
    of 0x1:
      return data
    of 0x9:
      var pong: string
      pong.add(chr(0x8A))
      pong.add(chr(data.len))
      pong.add(data)
      send(srv.client, pong)
    of 0x8:
      wsSendClose(srv.client)
      raise newException(CatchableError, "client closed")
    else:
      discard
