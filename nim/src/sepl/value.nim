## SEPL runtime values and their coercions.
import std/[strutils, tables, hashes, sequtils, math]

type
  SeplValueKind* = enum
    vkNull, vkBool, vkInt, vkFloat, vkStr, vkList, vkDict, vkObject, vkDb

  SeplDict* = ref object
    entries*: OrderedTable[string, SeplValue]

  SeplObject* = ref object
    className*: string
    fields*: OrderedTable[string, SeplValue]

  DbColumn* = object
    name*: string
    colType*: string    # text / number / integer / decimal / boolean / date
    primary*: bool

  DbTable* = object
    columns*: seq[DbColumn]
    rows*: seq[OrderedTable[string, SeplValue]]

  DbHandle* = ref object
    path*: string
    tables*: OrderedTable[string, DbTable]
    dirty*: bool

  SeplValue* = object
    case kind*: SeplValueKind
    of vkNull: discard
    of vkBool: b*: bool
    of vkInt: i*: int64
    of vkFloat: f*: float64
    of vkStr: s*: string
    of vkList: l*: ref seq[SeplValue]
    of vkDict: d*: SeplDict
    of vkObject: o*: SeplObject
    of vkDb: db*: DbHandle

proc newDict*(): SeplValue =
  var d: SeplDict
  new(d)
  d.entries = OrderedTable[string, SeplValue]()
  result = SeplValue(kind: vkDict, d: d)

proc newList*(items: seq[SeplValue] = @[]): SeplValue =
  var l: ref seq[SeplValue]
  new(l)
  l[] = items
  result = SeplValue(kind: vkList, l: l)

proc vkNullValue*(): SeplValue = SeplValue(kind: vkNull)

proc vkBool*(v: bool): SeplValue = SeplValue(kind: vkBool, b: v)
proc vkInt*(v: int64): SeplValue = SeplValue(kind: vkInt, i: v)
proc vkFloat*(v: float64): SeplValue = SeplValue(kind: vkFloat, f: v)
proc vkStr*(v: string): SeplValue = SeplValue(kind: vkStr, s: v)

proc pyRepr*(x: float64): string =
  ## Python-style float repr: shortest round-trip; whole values get ".0".
  if x == floor(x) and abs(x) < 1e16:
    return formatFloat(x, ffDecimal, 1)
  var s = $x
  if '.' notin s and 'e' notin s and 'E' notin s:
    s = s & ".0"
  return s

proc `$`*(v: SeplValue): string =
  case v.kind
  of vkNull:
    result = "nothing"
  of vkBool:
    result = (if v.b: "true" else: "false")
  of vkInt:
    result = $v.i
  of vkFloat:
    result = pyRepr(v.f)
  of vkStr:
    result = v.s
  of vkList:
    result = "[" & v.l[].mapIt($it).join(", ") & "]"
  of vkDict:
    var parts: seq[string] = @[]
    for k, val in v.d.entries:
      parts.add("'" & k & "': " & $val)
    result = "{" & parts.join(", ") & "}"
  of vkObject:
    result = "<" & v.o.className & ">"
  of vkDb:
    result = "<database " & v.db.path & ">"

proc toText*(v: SeplValue): string =
  ## The `say`/string-concat rendering of a value (SEPL's _to_text).
  case v.kind
  of vkFloat:
    result = pyRepr(v.f)
  else: result = $v

proc isNumber*(v: SeplValue): bool =
  v.kind in {vkInt, vkFloat}

proc asFloat*(v: SeplValue): float64 =
  case v.kind
  of vkInt:
    result = float64(v.i)
  of vkFloat:
    result = v.f
  else:
    result = 0.0

proc truthy*(v: SeplValue): bool =
  case v.kind
  of vkNull:
    result = false
  of vkBool:
    result = v.b
  of vkInt:
    result = v.i != 0
  of vkFloat:
    result = v.f != 0.0
  of vkStr:
    result = v.s.len > 0
  of vkList:
    result = v.l[].len > 0
  of vkDict:
    result = v.d.entries.len > 0
  of vkObject:
    result = true
  of vkDb:
    result = true

proc sameValue*(a, b: SeplValue): bool =
  ## SEPL equality (Python's ==): numbers compare across int/float.
  if a.kind in {vkInt, vkFloat} and b.kind in {vkInt, vkFloat}:
    return a.asFloat() == b.asFloat()
  if a.kind != b.kind:
    return false
  case a.kind
  of vkNull:
    result = true
  of vkBool:
    result = a.b == b.b
  of vkInt:
    result = a.i == b.i
  of vkFloat:
    result = a.f == b.f
  of vkStr:
    result = a.s == b.s
  of vkList:
    if cast[int](a.l) == cast[int](b.l):
      return true
    if a.l[].len != b.l[].len:
      return false
    for i in 0..<a.l[].len:
      if not sameValue(a.l[][i], b.l[][i]):
        return false
    return true
  of vkDict:
    if cast[int](a.d) == cast[int](b.d):
      return true
    if a.d.entries.len != b.d.entries.len:
      return false
    for k, va in a.d.entries:
      if not b.d.entries.hasKey(k):
        return false
      if not sameValue(va, b.d.entries[k]):
        return false
    return true
  of vkObject:
    if a.o == nil or b.o == nil:
      return a.o == nil and b.o == nil
    if a.o.className != b.o.className:
      return false
    if a.o.fields.len != b.o.fields.len:
      return false
    for k, va in a.o.fields:
      if not b.o.fields.hasKey(k):
        return false
      if not sameValue(va, b.o.fields[k]):
        return false
    return true
  of vkDb:
    result = cast[int](a.db) == cast[int](b.db)

proc compareValues*(a, b: SeplValue): int =
  ## For < > <= >= on numbers and text.
  if a.kind in {vkInt, vkFloat} and b.kind in {vkInt, vkFloat}:
    let x = a.asFloat()
    let y = b.asFloat()
    result = (if x < y: -1 elif x > y: 1 else: 0)
  elif a.kind == vkStr and b.kind == vkStr:
    result = cmp(a.s, b.s)
  elif a.kind == vkStr or b.kind == vkStr:
    # Python would raise; the interpreter turns this into a clean error
    # by returning a sentinel the caller checks.
    result = high(int)
  else:
    result = high(int)
