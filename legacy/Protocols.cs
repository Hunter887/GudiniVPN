using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.RegularExpressions;
using System.Web;
using System.Diagnostics;
using System.Security.Cryptography;
using System.IO.Compression;
using System.Reflection;
using Map=System.Collections.Generic.Dictionary<string,object>;

partial class Gudini {
 static string ProtocolName(string scheme){
  switch(scheme.ToLowerInvariant()){
   case "vless":return "VLESS";
   case "vmess":return "VMess";
   case "trojan":return "Trojan";
   case "ss":return "Shadowsocks";
   case "hy2":case "hysteria2":return "Hysteria2";
   case "wg":case "wireguard":return "WireGuard";
   case "awg":case "amneziawg":return "AmneziaWG";
   case "socks5":case "socks":return "SOCKS5";
   case "http":return "HTTP";
   default:return "";
  }
 }
 static string ProtocolLabel(){
  var key=selected>=0&&selected<links.Count?links[selected]:direct;
  return String.IsNullOrEmpty(key)?"VPN":ProtocolName(key.Split(':')[0]);
 }
 static string Un64(string value){
  string b=String.Concat(value.Where(c=>!Char.IsWhiteSpace(c))).Replace('-','+').Replace('_','/');
  return new UTF8Encoding(false,true).GetString(Convert.FromBase64String(b.PadRight((b.Length+3)/4*4,'=')));
 }
 static string Escape(string value){return Uri.EscapeDataString(value??"");}
 static string HostPort(string host,string port){
  int n;
  host=host.Trim('[',']');
  Require(Uri.CheckHostName(host)!=UriHostNameType.Unknown&&Int32.TryParse(port,out n)&&n>0&&n<=65535,"Проверьте сервер и порт.");
  return (host.Contains(":")?"["+host+"]":host)+":"+port;
 }
 static string Link(string scheme,string user,string host,string port,Map query,string title){
  return scheme+"://"+(user==""?"":Escape(user)+"@")+HostPort(host,port)+"?"+
   String.Join("&",query.Where(k=>k.Value!=null&&k.Value.ToString()!="").Select(k=>Escape(k.Key)+"="+Escape(k.Value.ToString())))+"#"+Escape(title);
 }
 static string CanonicalLink(string raw){
  string s=raw.Trim();int pos=s.IndexOf("://",StringComparison.Ordinal);
  Require(pos>0&&pos<=12&&s.Length<=16384,"Проверьте формат ссылки.");
  string scheme=s.Substring(0,pos).ToLowerInvariant(),part=s.Substring(pos+3);
  Require(ProtocolName(scheme)!="","Неизвестный протокол.");
  string[] parts=part.Split(new[]{'#'},2);string body=parts[0],name=parts.Length==2?Uri.UnescapeDataString(parts[1]):"";
  if(scheme=="vmess"&&!body.Contains("@")){
   var vm=json.Deserialize<Map>(Un64(body));
   return ConfigLink(vm,"vmess");
  }
  if(scheme=="ss"){
   string[] split=body.Split(new[]{'?'},2);string addr=split[0].TrimEnd('/');
   if(!addr.Contains("@"))addr=Un64(split[0]);
   int at=addr.LastIndexOf('@');Require(at>0,"Нет адреса Shadowsocks.");
   string auth=Uri.UnescapeDataString(addr.Substring(0,at));
   if(!auth.Contains(":"))auth=Un64(auth);
   body=Escape(auth)+"@"+addr.Substring(at+1)+(split.Length>1?"?"+split[1]:"");
  }
  if(scheme=="wg"||scheme=="wireguard"||scheme=="awg"||scheme=="amneziawg"){
   int at=body.IndexOf('@');
   if(at>=0)body=Escape(Uri.UnescapeDataString(body.Substring(0,at)))+body.Substring(at);
   body=body.Replace("+","%2B");
  }
  s=scheme+"://"+body+(name!=""?"#"+Escape(name):"");
  var u=new Uri(s);
  Require(s.Length<=16384&&u.IsAbsoluteUri&&u.Host!=""&&u.Port>0&&!Regex.IsMatch(body,@"\s"),"Проверьте адрес сервера и порт.");
  return s;
 }
 static string Pick(NameValueCollection q,params string[] names){
  foreach(string key in names)if(!String.IsNullOrEmpty(q[key]))return q[key];
  return "";
 }
 static int Number(string value,int fallback,int min,int max){
  int v;if(String.IsNullOrEmpty(value))return fallback;
  Require(Int32.TryParse(value,out v)&&v>=min&&v<=max,"Проверьте числовой параметр подключения.");return v;
 }
 static string[] Csv(string value){return (value??"").Split(',').Select(s=>s.Trim()).Where(s=>s!="").ToArray();}
 static Map OtherOutbound(Uri u){
  var q=HttpUtility.ParseQueryString(u.Query);
  string user=Uri.UnescapeDataString(u.UserInfo),proto=ProtocolName(u.Scheme);
  var output=new Map{{"tag","vpn"},{"server",u.DnsSafeHost},{"server_port",u.Port}};
  string transport=Pick(q,"type","network").ToLowerInvariant();
  if(transport==""||transport=="raw")transport="tcp";
  label=proto+" · "+transport.ToUpperInvariant();
  if(proto=="WireGuard"||proto=="AmneziaWG")return WireProfile(u,q,user);
  if(proto=="Shadowsocks"||proto=="SOCKS5"||proto=="HTTP"){
   string[] pair=user.Split(new[]{':'},2);
   if(proto=="Shadowsocks"){
    Require(pair.Length==2&&pair[1]!=""&&pair[0]!="","Нет пароля Shadowsocks.");
    string method=pair[0].ToLowerInvariant();
    if(method=="chacha20-poly1305")method="chacha20-ietf-poly1305";
    Require(new[]{"aes-128-gcm","aes-192-gcm","aes-256-gcm","chacha20-ietf-poly1305","xchacha20-ietf-poly1305","2022-blake3-aes-128-gcm","2022-blake3-aes-256-gcm","2022-blake3-chacha20-poly1305"}.Contains(method),"Метод Shadowsocks не поддерживается.");
    output["type"]="shadowsocks";output["method"]=method;output["password"]=pair[1];
    if(!String.IsNullOrEmpty(q["plugin"])){
     var opts=q["plugin"].Split(new[]{';'},2);
     Require(opts[0]=="obfs-local"||opts[0]=="v2ray-plugin","Плагин Shadowsocks не поддерживается.");
     output["plugin"]=opts[0];output["plugin_opts"]=opts.Length==2?opts[1]:"";
    }
   }else{
    string security=Pick(q,"security","tls").ToLowerInvariant();
    Require((security==""||security=="none"||security=="false"||security=="0")&&(u.AbsolutePath==""||u.AbsolutePath=="/"),"Нужен адрес обычного прокси без пути и TLS.");
    output["type"]=proto=="HTTP"?"http":"socks";
    if(proto=="SOCKS5")output["version"]="5";
    if(user!=""){Require(pair.Length==2,"Укажите логин и пароль прокси.");output["username"]=pair[0];output["password"]=pair[1];}
   }
   return output;
  }
  bool hy=proto=="Hysteria2";
  Require(hy||proto=="Trojan"||proto=="VMess","Неизвестный протокол.");
  output["type"]=proto.ToLowerInvariant();
  if(proto=="VMess"){
   Guid id;Require(Guid.TryParse(user,out id)&&id!=Guid.Empty,"Проверьте UUID VMess.");
   output["uuid"]=id.ToString();output["alter_id"]=Number(Pick(q,"aid","alterId"),0,0,65535);
   var cipher=Pick(q,"scy","cipher");output["security"]=cipher==""?"auto":cipher;
  }else{
   Require(user!="","Не указан пароль.");output["password"]=user;
  }
  var sec=Pick(q,"security","tls").ToLowerInvariant();
  if(sec=="true"||sec=="1"||hy||sec==""&&proto=="Trojan")sec="tls";
  if(sec=="tls"||sec=="reality"){
   var sni=Pick(q,"sni","peer","serverName","host");
   var tls=new Map{{"enabled",true},{"server_name",sni==""?u.DnsSafeHost:sni}};
   if(q["alpn"]!=null)tls["alpn"]=Csv(q["alpn"]);
   if(!hy&&(q["fp"]!=null&&q["fp"]!="none"||sec=="reality"))tls["utls"]=new {enabled=true,fingerprint=q["fp"]??"chrome"};
   if(sec=="reality"){
    Require(!String.IsNullOrEmpty(q["pbk"]),"Нет ключа REALITY.");
    tls["reality"]=new {enabled=true,public_key=q["pbk"].TrimEnd('='),short_id=q["sid"]??""};
   }
   output["tls"]=tls;
  }else Require(sec==""||sec=="none"||sec=="false"||sec=="0","Неизвестный тип TLS.");
  if(hy){
   label="Hysteria2 · QUIC";
   if(!String.IsNullOrEmpty(q["obfs"])){
    var pass=Pick(q,"obfs-password","obfsPassword");
    Require(q["obfs"]=="salamander"&&pass!="","Проверьте obfs Hysteria2.");
    output["obfs"]=new {type="salamander",password=pass};
   }
   Require(String.IsNullOrEmpty(q["mport"]),"Диапазон портов Hysteria2 не поддерживается.");
   return output;
  }
  string path=q["path"]??"/",host=q["host"]??"";
  if(transport=="ws"){
   var ws=new Map{{"type","ws"},{"path",path}};
   if(host!="")ws["headers"]=new {Host=host};
   output["transport"]=ws;
  }else if(transport=="grpc")output["transport"]=new {type="grpc",service_name=Pick(q,"serviceName","path")};
  else if(transport=="httpupgrade")output["transport"]=new {type=transport,path=path,host=host};
  else if(transport=="http"||transport=="h2")output["transport"]=new {type="http",path=path,host=Csv(host)};
  else Require(transport=="tcp","Этот транспорт не поддерживается.");
  return output;
 }
 static string WgKey(string v){
  try{
   var bytes=Convert.FromBase64String(v.Replace('-','+').Replace('_','/').PadRight(44,'='));
   if(bytes.Length==32&&bytes.Any(b=>b!=0))return Convert.ToBase64String(bytes);
  }catch(FormatException){}
  throw new FormatException("Проверьте ключ WireGuard.");
 }
 static readonly string[] awgFields={"jc","jmin","jmax","s1","s2","s3","s4","h1","h2","h3","h4","i1","i2","i3","i4","i5","j1","j2","j3","itime","version"};
 static Map WireProfile(Uri u,NameValueCollection q,string user){
  string priv=WgKey(user!=""?user:Pick(q,"privatekey","private-key")),pub=WgKey(Pick(q,"publickey","public-key","peerpublickey","pbk"));
  string psk=Pick(q,"presharedkey","pre-shared-key","psk");
  var local=Csv(Pick(q,"address","ip","local_address"));
  Require(local.Length>0,"Нужен адрес интерфейса WireGuard.");
  for(int i=0;i<local.Length;i++){
   IPAddress a;var parts=local[i].Split('/');
   Require(parts.Length<=2&&IPAddress.TryParse(parts[0],out a),"Проверьте адрес интерфейса.");
   a=IPAddress.Parse(parts[0]);int max=a.GetAddressBytes().Length*8;
   local[i]=a+"/"+Number(parts.Length==2?parts[1]:"",max,0,max);
  }
  string[] allowed=Csv(Pick(q,"allowedips","allowed-ips"));
  if(allowed.Length==0)allowed=new[]{"0.0.0.0/0","::/0"};
  foreach(var network in allowed)NormalizeRule(new RouteRule{kind="cidr",target=network});
  int mtu=Number(q["mtu"],1280,576,9000),keep=Number(Pick(q,"persistentkeepalive","keepalive"),0,0,65535);
  var reserved=Csv(q["reserved"]).Select(x=>Number(x,0,0,255)).ToArray();
  Require(reserved.Length==0||reserved.Length==3,"Нужны три байта reserved.");
  bool awg=ProtocolName(u.Scheme)=="AmneziaWG"||awgFields.Any(k=>q[k]!=null);
  label=(awg?"AmneziaWG":"WireGuard")+" · UDP";
  var wg=new Map{{"tag","vpn"},{"type","wg-bridge"},{"server",u.DnsSafeHost},{"server_port",u.Port},{"mtu",mtu}};
  if(awg){
   var opts=new Map();
   foreach(string field in awgFields){
    if(String.IsNullOrEmpty(q[field]))continue;
    if(Regex.IsMatch(field,@"^(jc|jmin|jmax|s[1-4]|itime|version)$"))
     opts[field]=Number(q[field],0,0,field=="jc"?128:field=="itime"?60000:65535);
    else{Require(q[field].Length<=2048&&!q[field].Any(Char.IsControl),"Проверьте параметры AmneziaWG.");opts[field]=q[field];}
   }
   Require(opts.Count!=0,"Не указаны параметры AmneziaWG.");
   wg["amnezia-wg-option"]=opts;
  }
  wg["private-key"]=priv;wg["public-key"]=pub;
  wg["persistent-keepalive"]=keep;wg["allowed-ips"]=allowed;
  foreach(string ip in local)wg[ip.Contains(":")?"ipv6":"ip"]=ip.Split('/')[0];
  if(psk!="")wg["pre-shared-key"]=WgKey(psk);
  if(reserved.Length>0)wg["reserved"]=reserved;
  return wg;
 }
 static readonly List<Process> bridges=new List<Process>();
 static string BridgeFile(){
  const string hash="C9FD94DDD922BBF0151D046F3B3DB4F4BE02DA9F8BFC32CF288ACDE0CD507F27";
  string dir=Path.Combine(dataFolder,"engine",hash.Substring(0,12));
  Directory.CreateDirectory(dir);
  string dest=Path.Combine(dir,"mihomo.exe");
  if(!File.Exists(dest)){
   string tmp=dest+"."+Guid.NewGuid().ToString("N");
   try{
    using(var zip=new ZipArchive(typeof(Gudini).Assembly.GetManifestResourceStream("mihomo.zip"),ZipArchiveMode.Read))
    using(var input=zip.Entries.Single().Open())
    using(var output=File.Open(tmp,FileMode.CreateNew,FileAccess.Write))input.CopyTo(output);
    UpdateWorker.Verify(tmp,hash.ToLowerInvariant());
    try{File.Move(tmp,dest);}catch(IOException){if(!File.Exists(dest))throw;}
   }finally{if(File.Exists(tmp))File.Delete(tmp);}
  }
  UpdateWorker.Verify(dest,hash.ToLowerInvariant());
  return dest;
 }
 static void StartBridges(ref string data){
  if(!data.Contains("\"wg-bridge\""))return;
  var root=json.Deserialize<Map>(data);
  var outputs=(System.Collections.IList)root["outbounds"];
  for(int i=0;i<outputs.Count;i++){
   var node=(Map)outputs[i];if((string)node["type"]!="wg-bridge")continue;
   string tag=(string)node["tag"];
   int port=Meter.Create().port;string pass=Guid.NewGuid().ToString("N");
   node["type"]="wireguard";node["name"]="awg-node";node["port"]=node["server_port"];node["udp"]=true;
   node.Remove("tag");node.Remove("server_port");node.Remove("bind_interface");
   var config=new Map{{"socks-port",port},{"bind-address","127.0.0.1"},{"allow-lan",false},
    {"authentication",new[]{"gudini:"+pass}},{"mode","rule"},{"log-level","silent"},{"ipv6",true},
    {"proxies",new[]{node}},{"rules",new[]{"MATCH,awg-node"}},{"profile",new Map{{"store-selected",false}}}};
   string engine=BridgeFile();
   var start=new ProcessStartInfo(engine,"-d . -f -"){CreateNoWindow=true,UseShellExecute=false,RedirectStandardInput=true,
     RedirectStandardOutput=true,RedirectStandardError=true,WorkingDirectory=Path.GetDirectoryName(engine)};
   var bridge=Process.Start(start);bridges.Add(bridge);ProtectChild(bridge);
   bridge.BeginOutputReadLine();bridge.BeginErrorReadLine();
   var bytes=Encoding.UTF8.GetBytes(json.Serialize(config));
   bridge.StandardInput.BaseStream.Write(bytes,0,bytes.Length);bridge.StandardInput.Close();
   var clock=Stopwatch.StartNew();
   while(true){
    Require(!bridge.HasExited&&clock.ElapsedMilliseconds<7000,"Mihomo не запустил WireGuard / AmneziaWG. Проверьте конфигурацию.");
    try{using(var c=new TcpClient("127.0.0.1",port))break;}catch(SocketException){System.Threading.Thread.Sleep(60);}
   }
   outputs[i]=new {type="socks",tag=tag,server="127.0.0.1",server_port=port,version="5",username="gudini",password=pass};
  }
  data=json.Serialize(root);
 }
 static void StopBridges(){
  foreach(var child in bridges){
   try{if(!child.HasExited)child.Kill();child.WaitForExit(2500);}catch{}
   child.Dispose();
  }
  bridges.Clear();
 }
 static Assembly EmbeddedYaml(object sender,ResolveEventArgs e){
  if(new AssemblyName(e.Name).Name!="YamlDotNet")return null;
  using(var input=typeof(Gudini).Assembly.GetManifestResourceStream("YamlDotNet.dll"))
  using(var bytes=new MemoryStream()){input.CopyTo(bytes);return Assembly.Load(bytes.ToArray());}
 }
 static void TestNodeImports(){
  const string id="11111111-2222-4444-8888-555555555555";
  var vm="vmess://"+Convert.ToBase64String(Encoding.UTF8.GetBytes(json.Serialize(new {v="2",ps="🇯🇵 Tokyo",add="example.org",port="443",id=id,aid="0",net="ws",path="/test",host="example.org",tls="tls"})));
  var ss="ss://"+Convert.ToBase64String(Encoding.UTF8.GetBytes("aes-128-gcm:sample@example.org:443"))+"#🇩🇪 Berlin";
  string key=Convert.ToBase64String(Guid.NewGuid().ToByteArray().Concat(Guid.NewGuid().ToByteArray()).ToArray());
  string ini="[Interface]\r\nPrivateKey = "+key+"\r\nAddress = 10.91.0.2/32\r\n[Peer]\r\nPublicKey = "+key+"\r\nEndpoint = example.org:51820\r\nAllowedIPs = 0.0.0.0/0";
  var wg=Decode(ini).Single();var awg=Decode(ini.Replace("[Peer]","Jc = 3\nJmin = 15\nJmax = 40\n[Peer]")).Single();
  var mixed=String.Join("\n",new[]{"invalid://example.org",vm,ss,"trojan://demo@example.org:443#🇫🇷 Paris","hy2://demo@example.org:443?sni=example.org#🇸🇪 Stockholm","socks5://example.org:1080#🇪🇪 Tallinn","http://example.org:8000#🇫🇮 Helsinki",wg+"#🇳🇱 Amsterdam",awg+"#🇮🇹 Milan","vless://"+id+"@example.org:443?security=tls#🇵🇱 Warsaw",vm});
  var nodes=Decode(Convert.ToBase64String(Encoding.UTF8.GetBytes(mixed)));
  Require(nodes.Count==9&&nodes.All(x=>new Node(x,0).Host=="example.org")&&nodes.All(x=>CanonicalLink(x)==x),"mixed subscription");
  string yaml="proxies:\n  - {name: Berlin, type: ss, server: example.org, port: 443, cipher: aes-128-gcm, password: demo}\n  - name: Tokyo\n    server: example.org\n    port: 443\n    type: vmess\n    uuid: "+id+"\n    network: ws\n    tls: true\n    ws-opts: {path: /test}";
  var clash=Decode(yaml);Require(clash.Count==2&&clash[1].Contains("security=tls"),"Clash YAML");
  var sb=Decode(json.Serialize(new {outbounds=new object[]{new {type="direct"},new {type="trojan",server="example.org",server_port=443,password="demo",tls=new {enabled=true}}}}));
  Require(sb.Count==1&&sb[0].StartsWith("trojan://"),"sing-box JSON");
  var xr=Decode(json.Serialize(new {outbounds=new[]{new {protocol="vless",settings=new {vnext=new[]{new {address="example.org",port=443,users=new[]{new {id=id}}}}},streamSettings=new {network="tcp",security="tls"}}}}));
  Require(xr.Single().StartsWith("vless://"),"Xray JSON");
  foreach(var item in nodes){
   var configText=Parse(item,IPAddress.Loopback);
   if(configText.Contains("wg-bridge"))continue;
   using(var process=Launch("check",configText)){process.WaitForExit();Require(process.ExitCode==0,"core check "+new Uri(item).Scheme);}
  }
  var previous=library;
  try{
   library=new Library();draft.Password=mixed;ApplyDraft();win.UpdateLayout();
   Require(links.Count==9&&config!=null&&!Find<System.Windows.Controls.Button>("Reload").IsEnabled,"import local list");
   for(int j=0;j<all.Count;j++)all[j].Set(23+j*7);
   Details();RenderRows();win.UpdateLayout();
   RenderExample("protocols.png");
   ShowMenu(true);win.UpdateLayout();RenderExample("import.png");
  }finally{library=previous;LoadActive();ShowMenu(true);}
 }
}