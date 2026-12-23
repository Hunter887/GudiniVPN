using System;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Linq;
using System.Text;
using System.Diagnostics;
using System.Security.Cryptography;
using System.Web.Script.Serialization;
using System.Windows.Controls;
using System.Collections.Generic;
using System.Threading.Tasks;
using Map=System.Collections.Generic.Dictionary<string,object>;

partial class Gudini {
 static readonly JavaScriptSerializer json=new JavaScriptSerializer{RecursionLimit=24};
 static Process xp;
 static Map xstream;
 static string xhost,xid;
 static int xport;

 static Button refresh;

 static List<string> links=new List<string>();
 static string savedUrl="";
 static bool editing;
 static string Hwid(string domain){
  string guid=Microsoft.Win32.Registry.GetValue(@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Cryptography","MachineGuid",null) as string;
  Require(!string.IsNullOrEmpty(guid),"Не удалось получить идентификатор Windows.");
  using(var sha=SHA256.Create())return BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes("LumaVPN/"+domain.ToLowerInvariant()+"/"+guid)),0,16).Replace("-","").ToLowerInvariant();
 }
 static List<string> Decode(string raw){
  raw=raw.Trim().TrimStart('\ufeff');
  Require(raw.Length>0,"Сервер вернул пустую подписку. Проверьте её статус у провайдера.");
  Require(!raw.StartsWith("<"),"Сервер вернул веб-страницу. Нужна ссылка для импорта в VPN-клиент.");
  Require(!raw.StartsWith("{")&&!raw.StartsWith("["),"Получен JSON. Выберите у провайдера подписку в формате VLESS или Base64.");
  if(!raw.Contains("://")){
   string b=String.Concat(raw.Where(c=>!Char.IsWhiteSpace(c))).Replace('-','+').Replace('_','/');
   try{raw=Encoding.UTF8.GetString(Convert.FromBase64String(b.PadRight((b.Length+3)/4*4,'=')));}
   catch{throw new FormatException("Нужна подписка со списком VLESS в текстовом формате или Base64.");}
  }
  var list=raw.Split('\r','\n').Select(x=>x.Trim()).Where(x=>x.StartsWith("vless://",StringComparison.OrdinalIgnoreCase)&&x.Length<=16384).Distinct().Take(500).ToList();
  Require(list.Count>0,"В ответе нет VLESS-ссылок. Выберите текстовую подписку или Base64.");
  return list;
 }
 static HttpWebRequest Request(Uri url){
  var req=(HttpWebRequest)WebRequest.Create(url);
  req.Timeout=15000;req.ReadWriteTimeout=15000;req.AllowAutoRedirect=false;
  req.AutomaticDecompression=DecompressionMethods.GZip|DecompressionMethods.Deflate;
  req.KeepAlive=false;
  req.UserAgent="Gudini/1.8.2 (Windows)";
  req.Accept="text/plain, application/octet-stream, */*;q=0.5";
  req.Headers["x-hwid"]=Hwid(url.IdnHost);
  req.Headers["x-device-os"]="Windows";
  req.Headers["x-ver-os"]=Convert.ToString(Microsoft.Win32.Registry.GetValue(@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion","CurrentBuildNumber","Windows"));
  req.Headers["x-device-model"]="Windows PC";
  return req;
 }
 static string ResponseError(int code,WebHeaderCollection headers){
  string prefix="HTTP "+code+". ";
  if(String.Equals(headers["x-hwid-limit-exceeded"],"true",StringComparison.OrdinalIgnoreCase))return prefix+"Сервер сообщил о превышении лимита устройств.";
  if(String.Equals(headers["x-hwid-not-supported"],"true",StringComparison.OrdinalIgnoreCase))return prefix+"Сервер не принял HWID клиента.";
  switch(code){
   case 200:return null;
   case 204:return prefix+"Сервер вернул пустой ответ.";
   case 400:return prefix+"Сервер отклонил запрос. Проверьте полноту ссылки.";
   case 401:case 403:return prefix+"Доступ запрещён. Проверьте статус подписки и поддержку клиента у провайдера.";
   case 404:case 410:return prefix+"Подписка не найдена. Скопируйте актуальную ссылку у провайдера.";
   case 407:return prefix+"Системный прокси требует авторизации.";
   case 429:return prefix+"Слишком много запросов. Повторите позже.";
   default:return prefix+(code>=500?"Ошибка сервера подписки. Повторите позже.":"Неожиданный ответ сервера подписки.");
  }
 }
 static string NetworkError(WebException e){
  switch(e.Status){
   case WebExceptionStatus.Timeout:return "Сервер подписки не ответил за 15 секунд.";
   case WebExceptionStatus.TrustFailure:return "Windows не доверяет сертификату сервера. Проверьте адрес и дату на компьютере.";
   case WebExceptionStatus.SecureChannelFailure:return "Не удалось согласовать TLS с сервером подписки.";
   case WebExceptionStatus.NameResolutionFailure:return "DNS не смог определить IP сервера подписки. Проверьте домен и подключение.";
   case WebExceptionStatus.ProxyNameResolutionFailure:return "Недоступен системный прокси Windows.";
   case WebExceptionStatus.ConnectFailure:return "Не удалось подключиться к серверу. Проверьте доступность адреса и порта.";
   default:return "Соединение с сервером подписки прервано ("+e.Status+").";
  }
 }
 static HttpWebResponse OpenSubscription(Uri url){
  try{return (HttpWebResponse)Request(url).GetResponse();}
  catch(WebException e){
   var response=e.Response as HttpWebResponse;
   if(response==null)throw;
   return response;
  }
 }
 static Uri Redirect(Uri url,string location){
  Uri next;
  Require(!String.IsNullOrEmpty(location)&&Uri.TryCreate(url,location,out next),"Сервер не указал адрес перенаправления.");
  next=new Uri(url,location);
  Require(next.Scheme=="https"&&next.IdnHost==url.IdnHost&&next.Port==url.Port&&next.UserInfo=="","Переход на другой адрес остановлен. Вставьте конечную HTTPS-ссылку от провайдера.");
  return next;
 }
 static void CheckSubscriptionErrors(){
  var headers=new WebHeaderCollection();
  Require(ResponseError(403,headers).Contains("403")&&ResponseError(200,headers)==null,"HTTP");
  headers["x-hwid-limit-exceeded"]="True";
  Require(ResponseError(403,headers).Contains("лимита"),"HWID error");
  var from=new Uri("https://example.org/a");
  Require(Redirect(from,"/b").AbsolutePath=="/b","redirect");
  try{Redirect(from,"https://example.net/b");throw new Exception("cross host");}catch(FormatException){}
  Require(NetworkError(new WebException("",WebExceptionStatus.SecureChannelFailure)).Contains("TLS"),"TLS");
 }
 static List<string> ManagedFetch(Uri url){
  for(int hop=0;hop<=4;hop++)
  using(var r=OpenSubscription(url)){
   int code=(int)r.StatusCode;
   Log("Подписка | HTTP "+code);
   if(code==301||code==302||code==303||code==307||code==308){
    url=Redirect(url,r.Headers["Location"]);continue;
   }
   string error=ResponseError(code,r.Headers);
   if(error!=null){Log(error);throw new FormatException(error);}
   using(var s=r.GetResponseStream())using(var m=new MemoryStream()){
    byte[] buf=new byte[8192];int n;
    while((n=s.Read(buf,0,buf.Length))>0){Require(m.Length+n<=1048576,"Подписка больше 1 МБ.");m.Write(buf,0,n);}
    receivedInterval=IntervalHours(r.Headers["profile-update-interval"]);
    Metadata(r.Headers["profile-title"],r.Headers["subscription-userinfo"]);
    return Decode(Encoding.UTF8.GetString(m.ToArray()));
   }
  }
  throw new FormatException("Слишком много перенаправлений. Вставьте конечный адрес подписки.");
 }
 static void Populate(int index){
  editing=true;
  selected=links.Count==0?-1:Math.Max(0,Math.Min(index,links.Count-1));
  ReplaceRows(null);editing=false;Changed();
 }
 static void XProfile(Uri u,System.Collections.Specialized.NameValueCollection q,string sec,string id){
  Require(sec!="none","Для XHTTP используйте ссылку с TLS или REALITY."); string mode=q["mode"]??"auto";
  Require(new[]{"auto","packet-up","stream-up","stream-one"}.Contains(mode),"Неизвестный режим XHTTP.");
  Require(string.IsNullOrEmpty(q["flow"]),"Для XHTTP нужна ссылка без flow Vision.");
  xhost=u.DnsSafeHost;xport=u.Port;xid=id;
  var settings=new Map{{"path",q["path"]??"/"},{"host",String.IsNullOrEmpty(q["host"])?(q["sni"]??xhost):q["host"]},{"mode",mode}};
  var extra=new Map();
  if(!string.IsNullOrWhiteSpace(q["extra"])){
   try{extra=json.Deserialize<Map>(q["extra"]);}catch{throw new FormatException("Ошибка JSON в параметре extra.");}
   Require(extra!=null&&!extra.ContainsKey("downloadSettings"),"Отдельный канал downloadSettings пока не поддерживается.");
  }
  var headers=extra.ContainsKey("headers")?extra["headers"] as Map:new Map();
  Require(headers!=null,"Ошибка headers в extra.");
  string field=headers.Keys.FirstOrDefault(k=>k.Equals("x-hwid",StringComparison.OrdinalIgnoreCase));
  string marker=field==null?"":Convert.ToString(headers[field]);
  string hint=(q["hwid"]??q["x-hwid"]??"").ToLowerInvariant();
  if(legacyHwid||hint=="1"||hint=="true"||hint=="auto"||
    (field!=null&&new[]{"","auto","{hwid}","$hwid","{{hwid}}"}.Contains(marker.ToLowerInvariant()))){
   headers[field??"x-hwid"]=Hwid(xhost);extra["headers"]=headers;
  }
  if(extra.Count>0)settings["extra"]=extra;
  xstream=new Map{{"network","xhttp"},{"security",sec},{"xhttpSettings",settings}};
  string sni=string.IsNullOrEmpty(q["sni"])?xhost:q["sni"];
  string fp=string.IsNullOrEmpty(q["fp"])?"chrome":q["fp"];
  if(sec=="tls"){
   var tls=new Map{{"serverName",sni},{"fingerprint",fp}};
   if(!string.IsNullOrEmpty(q["alpn"]))tls["alpn"]=q["alpn"].Split(',');
   xstream["tlsSettings"]=tls;
  }
  if(sec=="reality")xstream["realitySettings"]=new {serverName=sni,fingerprint=fp,password=q["pbk"],shortId=q["sid"]??"",spiderX=q["spx"]??"/"};
 }
 static string PrepareX(ref string data,IPAddress ip){
  var sb=json.Deserialize<Map>(data);
  var outputs=(System.Collections.IList)sb["outbounds"];
  var inbound=new List<object>();var outbound=new List<object>();var routes=new List<object>();
  var skip=new List<string>();
  if(remoteFallback!=0)skip.Add(ServerPrefix(ip));
  for(int i=0;i<outputs.Count;i++){
   var output=(Map)outputs[i];string tag=(string)output["tag"];
   var x=tag=="vpn"?new ExtraRoute{Address=ip,Port=xport,Id=xid,Stream=xstream}:extraRoutes.Values.FirstOrDefault(e=>(string)e.Output["tag"]==tag);
   if(x==null||x.Stream==null)continue;
   var l=new TcpListener(IPAddress.Loopback,0);l.Start();int port=((IPEndPoint)l.LocalEndpoint).Port;l.Stop();
   string pass=Guid.NewGuid().ToString("N");
   outputs[i]=new {type="socks",tag=tag,server="127.0.0.1",server_port=port,version="5",username="luma",password=pass};
   skip.Add(ServerPrefix(x.Address));
   inbound.Add(new {tag="in-"+tag,listen="127.0.0.1",port=port,protocol="socks",settings=new {auth="password",accounts=new[]{new {user="luma",pass=pass}},udp=true,ip="127.0.0.1"}});
   outbound.Add(new {tag=tag,protocol="vless",settings=new {vnext=new[]{new {address=x.Address.ToString(),port=x.Port,users=new[]{new {id=x.Id,encryption="none"}}}}},streamSettings=x.Stream});
   routes.Add(new {type="field",inboundTag=new[]{"in-"+tag},outboundTag=tag});
  }
  if(Net.Tun)((Map)((System.Collections.IList)sb["inbounds"])[0])["route_exclude_address"]=skip.Distinct().ToArray();
  data=json.Serialize(sb);
  return json.Serialize(new {log=new {loglevel="warning"},inbounds=inbound,outbounds=outbound,routing=new {rules=routes}});
 }
 static void StartX(ref string data,IPAddress ip){
  var xc=PrepareX(ref data,ip);
  using(var check=Launch("check",xc,true)){
   if(!check.WaitForExit(6000)){check.Kill();throw new Exception();}
   Require(check.ExitCode==0,"Xray отклонил настройки XHTTP. Проверьте mode, extra и TLS.");
  }
  Launch("run",xc,true);
  Require(!xp.WaitForExit(400),"Не удалось запустить Xray.");
 }
}



