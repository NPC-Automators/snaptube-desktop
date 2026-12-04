#!/usr/bin/env python3
"""Independent protobuf wire encoder (from EXTRACTOR-RE.md s5.1 inventory).
NOT the Kotlin codec: plain protobuf rules - tag = field<<3|wiretype,
varint = 7 bits/byte LE groups, sint32 = zigzag, float = LE fixed32."""
import struct

def varint(v):
    v &= (1 << 64) - 1
    out = bytearray()
    while True:
        if v & ~0x7F == 0:
            out.append(v); return bytes(out)
        out.append((v & 0x7F) | 0x80); v >>= 7

def tag(n, wt): return varint((n << 3) | wt)

def F(n, kind, v):
    if kind in ('i32','i64','u32','u64','b','e'):
        return tag(n,0) + varint(1 if v is True else 0 if v is False else v)
    if kind == 's32':
        zz = ((v << 1) ^ (v >> 31)) & 0xFFFFFFFF
        return tag(n,0) + varint(zz)
    if kind == 'f32':
        return tag(n,5) + struct.pack('<f', v)
    if kind == 's':
        b = v.encode(); return tag(n,2) + varint(len(b)) + b
    if kind == 'by':
        b = bytes(v); return tag(n,2) + varint(len(b)) + b
    if kind == 'm':
        return tag(n,2) + varint(len(v)) + v
    raise ValueError(kind)

def M(*fields): return b''.join(fields)

def hx(b): return ', '.join('0x%02X' % x for x in b)

out = {}
# --- leaf/common ---
out['Range'] = M(F(1,'i32',-1), F(2,'i32',300), F(3,'i32',5), F(4,'i32',99))
out['TimeRange'] = M(F(1,'i64',90000), F(2,'i64',45000), F(3,'i32',1000))
out['HttpHeader'] = M(F(1,'s','X-H'), F(2,'s','val'))
out['KeyValuePair'] = M(F(1,'s','k1'), F(2,'s','v1'))
out['KeyValue'] = M(F(1,'s','k'), F(2,'s','v'), F(3,'by',[0xDE,0xAD]))
out['IdentifierToken'] = M(F(1,'i32',300), F(5,'i32',7))
out['AuthorizedFormat'] = M(F(1,'i32',2), F(2,'b',False))
fmt137 = M(F(1,'i32',137))
fmt251 = M(F(1,'i32',251))
out['PlaybackAuthorization'] = M(F(1,'m',out['AuthorizedFormat']), F(2,'by',[0x0A]))
# note: AuthorizedFormat above uses track_type=2; for PlaybackAuth inner use (1,true):
auth_inner = M(F(1,'i32',1), F(2,'b',True))
out['PlaybackAuthorization'] = M(F(1,'m',auth_inner), F(2,'by',[0x0A]))
out['SnackbarMessage'] = M(F(1,'i32',17))
# --- data ---
kv_h = M(F(1,'s','h'), F(2,'s','1'))
kv_o = M(F(1,'s','o'), F(3,'by',[3]))
out['DataParams'] = M(F(1,'s','https://x'), F(2,'i64',10), F(3,'i64',20), F(4,'i64',30),
    F(5,'i64',40), F(6,'i32',5000), F(7,'e',1), F(7,'e',2), F(8,'m',kv_h), F(9,'m',kv_o), F(10,'s','GET'))
out['MediaPacket'] = M(F(1,'e',2), F(2,'i64',100), F(4,'i64',200), F(5,'i64',300),
    F(6,'i64',400), F(7,'i32',5), F(8,'by',[1,2,3]))
stream_info = M(F(1,'s','video'), F(2,'e',1), F(3,'s','video/mp4'), F(4,'s','720p'), F(5,'s','en'))
kv_m = M(F(1,'s','m'), F(2,'s','n'))
out['DataSourceInfo'] = M(F(1,'m',stream_info), F(2,'i64',12345), F(3,'i64',60000), F(4,'m',kv_m), F(5,'i32',200))
out['StreamInfo'] = M(F(1,'s','audio'), F(2,'e',2), F(3,'s','audio/mp4'), F(4,'s','128k'), F(5,'s','en'))
out['DataError'] = M(F(1,'i32',404), F(2,'s','nf'), F(3,'s','d'))
# --- onesie ---
out['UstreamerFlags'] = M(F(2,'b',True))
ustreamer = out['UstreamerFlags']
out['InnertubeRequest'] = M(F(1,'by',[1]), F(2,'by',[2,3]), F(5,'by',[4]), F(6,'by',[5]),
    F(7,'by',[6]), F(9,'s','rpc'), F(10,'b',True), F(13,'b',False), F(14,'b',True),
    F(15,'m',ustreamer), F(16,'by',[7]), F(17,'b',False))
hdr_x1 = M(F(1,'s','X'), F(2,'s','1'))
out['OnesieInnertubeRequest'] = M(F(1,'s','https://u'), F(2,'m',hdr_x1), F(3,'s','{}'), F(4,'b',True), F(6,'b',False))
out['CryptoParams'] = M(F(4,'by',[0xAA]), F(5,'by',[0xBB,0xCC]), F(6,'e',2))
crypto2 = M(F(4,'by',[1]), F(5,'by',[2]), F(6,'e',1))
um1 = M(F(2,'s','v2'))
um2 = M(F(1,'s','999'))
out['UnknownMessage1'] = um1
out['UnknownMessage2'] = M(F(1,'s','999'), F(1,'s','998'))
um2b = M(F(1,'s','999'))
out['OnesieHeader'] = M(F(1,'e',1), F(2,'s','v'), F(3,'s','137'), F(4,'m',crypto2), F(5,'u64',4242),
    F(7,'i64',100000), F(11,'s','140'), F(15,'s','x'), F(18,'i64',3), F(23,'m',um1), F(34,'m',um2b))
hdr_ct = M(F(1,'s','X-R'), F(2,'s','ok'))
out['OnesieInnertubeResponse'] = M(F(1,'e',1), F(2,'i32',200), F(3,'m',hdr_ct), F(4,'by',[0x0A]))
cas360 = M(F(21,'i32',360))
itr_small = M(F(1,'by',[1]))
sc_po = M(F(2,'by',[9]))
fmt18 = M(F(1,'i32',18))
br_small = M(F(1,'m',fmt18), F(2,'i64',0), F(3,'i64',1), F(4,'i32',0), F(5,'i32',0))
rpp_rt = M(F(1,'s','rt'))
out['OnesieRequest'] = M(F(1,'s','https://a'), F(1,'s','https://b'), F(2,'m',cas360), F(3,'m',itr_small),
    F(4,'by',[8]), F(5,'i32',1080), F(6,'i32',1920), F(10,'m',sc_po), F(13,'e',1), F(14,'m',br_small), F(15,'m',rpp_rt))
# --- request ---
out['ClientAbrState'] = M(
    F(13,'i64',123456), F(14,'s32',-3), F(16,'i32',1080), F(17,'i32',4), F(18,'i32',1920),
    F(19,'i32',1080), F(20,'i64',8000000), F(21,'i32',720), F(22,'b',False), F(23,'i64',5000000),
    F(24,'e',10), F(25,'e',30), F(26,'e',1), F(27,'e',5), F(28,'i64',42000), F(30,'b',True),
    F(32,'e',2), F(34,'i32',1), F(35,'f32',1.5), F(40,'i32',1), F(46,'b',True),
    F(63,'by',[7]), F(69,'s','en'), F(79,'m',M(F(1,'m',M(F(1,'i32',0), F(2,'b',False))))))
pa_v = M(F(1,'s','v'), F(2,'u64',777))
kob = M(F(1,'m',pa_v))
ypa123 = M(F(1,'i32',1), F(2,'i32',2), F(3,'i32',3))
ypa9 = M(F(1,'i32',9))
tr = M(F(1,'i64',0), F(2,'i64',10), F(3,'i32',1000))
fmt137lm = M(F(1,'i32',137), F(2,'u64',5))
out['BufferedRange'] = M(F(1,'m',fmt137lm), F(2,'i64',0), F(3,'i64',10000), F(4,'i32',0), F(5,'i32',3),
    F(6,'m',tr), F(9,'m',kob), F(11,'m',ypa123), F(12,'m',ypa9))
fmt140 = M(F(1,'i32',140))
out['Zpa'] = M(F(1,'m',fmt140), F(2,'i64',5), F(3,'i64',6), F(4,'i32',7), F(5,'i32',8), F(12,'m',ypa9))
zpa_small = M(F(1,'m',fmt137), F(2,'i64',0), F(3,'i64',1), F(4,'i32',0), F(5,'i32',0))
out['Pqa'] = M(F(1,'m',fmt137), F(1,'m',fmt251), F(2,'m',zpa_small), F(3,'s','c1'))
f4_123 = M(F(1,'i32',1), F(2,'i32',2), F(3,'i32',3))
out['Lo'] = M(F(1,'m',fmt137), F(2,'i32',11), F(3,'i32',12), F(4,'m',f4_123), F(5,'i32',13))
out['LoField4'] = f4_123
out['OQa'] = M(F(1,'s','a'), F(1,'s','b'), F(2,'by',[1]), F(3,'s','c'), F(4,'i32',4), F(5,'i32',5), F(6,'s','d'))
pa_w = M(F(1,'s','w'), F(2,'u64',888))
out['Kob'] = M(F(1,'m',pa_v), F(1,'m',pa_w))
out['KobPa'] = pa_v
out['YPa'] = ypa123
vfc = M(F(1,'i32',1), F(3,'i32',1080), F(4,'i32',1920), F(11,'i32',60), F(12,'i32',12000000), F(15,'b',True))
afc = M(F(1,'i32',2), F(2,'i32',2), F(3,'i32',256000), F(6,'i32',3))
out['VideoFormatCapability'] = vfc
out['AudioFormatCapability'] = afc
out['MediaCapabilities'] = M(F(1,'m',vfc), F(2,'m',afc), F(5,'i32',1))
gl = M(F(1,'s','Adreno'), F(2,'i32',3), F(3,'i32',2))
out['GLDeviceInfo'] = gl
out['ClientInfo'] = M(F(12,'s','Google'), F(13,'s','Pixel'), F(16,'i32',1), F(17,'s','2.0'),
    F(18,'s','Android'), F(19,'s','14'), F(21,'s','en'), F(22,'s','US'), F(37,'i32',1080),
    F(38,'i32',2400), F(39,'f32',2.5), F(40,'f32',5.5), F(41,'i32',420), F(46,'e',1),
    F(50,'i32',24), F(55,'i32',1080), F(56,'i32',2400), F(64,'i32',34), F(65,'f32',2.625),
    F(67,'i64',360), F(80,'s','UTC'), F(92,'s','x'), F(102,'m',gl))
out['SabrContextNested'] = M(F(1,'i32',3), F(2,'by',[1,2]))
hqa = M(F(1,'i32',200), F(2,'s','ok'))
out['Hqa'] = hqa
out['Gqa'] = M(F(1,'by',[5]), F(2,'m',hqa))
# --- response ---
out['PlaybackCookie'] = M(F(1,'i32',1), F(2,'i32',2), F(7,'m',fmt137), F(8,'m',fmt251))
out['ReloadPlaybackParams'] = M(F(1,'s','tok'))
out['ReloadPlaybackContext'] = M(F(1,'m',M(F(1,'s','tok2'))))
out['SabrContextSendingPolicy'] = M(F(1,'i32',1), F(1,'i32',2), F(2,'i32',3), F(3,'i32',4), F(3,'i32',5), F(3,'i32',6))
rap1 = M(F(1,'i32',1000), F(2,'i32',2000))
rap2 = M(F(1,'i32',3000), F(2,'i32',4000))
out['ReadaheadPolicy'] = rap1
out['PlaybackStartPolicy'] = M(F(1,'m',rap1), F(2,'m',rap2))
item = M(F(1,'i32',2), F(2,'i32',3), F(3,'i32',4000))
out['RequestCancellationItem'] = item
out['RequestCancellationPolicy'] = M(F(1,'i32',1), F(2,'m',item), F(3,'i32',5))
out['StreamProtectionStatus'] = M(F(1,'i32',3), F(2,'i32',1))

for k, v in out.items():
    print(f"### {k} len={len(v)}")
    print(hx(v))
print("total messages:", len(out))
