using System;
using System.IO;
using System.Linq;
using System.Collections;
using System.Collections.Generic;
using System.Text;
using System.Text.RegularExpressions;
using YamlDotNet.Core;
using YamlDotNet.Core.Events;
using Map=System.Collections.Generic.Dictionary<string,object>;

partial class Gudini {
 // Consume plain data only. No CLR type resolution, aliases, providers or executable hooks.
 static object ReadYaml(Parser reader,int depth,ref int left){
  if(depth>32||--left<1)throw new FormatException();
  var token=reader.Current;reader.MoveNext();
  if(token is Scalar)return ((Scalar)token).Value;
  if(token is SequenceStart){
   var list=new List<object>();
   while(!(reader.Current is SequenceEnd))list.Add(ReadYaml(reader,depth+1,ref left));
   reader.MoveNext();return list;
  }
  if(token is MappingStart){
   var map=new Map();
   while(!(reader.Current is MappingEnd)){
    var key=ReadYaml(reader,depth+1,ref left) as string;
    if(key==null||map.ContainsKey(key))throw new FormatException();
    map[key]=ReadYaml(reader,depth+1,ref left);
   }
   reader.MoveNext();return map;
  }
  throw new FormatException();
 }
 static object YamlData(string raw){
  var parser=new Parser(new StringReader(raw));
  parser.MoveNext();parser.MoveNext();parser.MoveNext();int left=60000;
  var root=ReadYaml(parser,0,ref left);
  if(!(parser.Current is DocumentEnd)||!parser.MoveNext()||!(parser.Current is StreamEnd))throw new FormatException();
  return root;
 }
 static object At(Map map,string key){
  object result;return map!=null&&map.TryGetValue(key,out result)?result:null;
 }
 static string Val(Map map,params string[] keys){
  foreach(string key in keys){
   var v=At(map,key);
   if(v==null||v is Map)continue;
   if(v is IList)return String.Join(",",((IList)v).Cast<object>().Select(x=>Convert.ToString(x)));
   if(v.ToString()!="")return v.ToString();
  }
  return "";
 }
 static string ConfigLink(Map m,string forced=null){
  string type=(forced??Val(m,"type","protocol")).ToLowerInvariant();
  if(type==""&&At(m,"method")!=null)type="ss";
  if(type=="shadowsocks")type="ss";
  if(type=="hysteria2")type="hy2";
  if(type=="wireguard")type="wg";
  if(type=="amneziawg")type="awg";
  Require(ProtocolName(type)!="","Неизвестный протокол.");
  string title=Val(m,"name","ps","tag","remarks");
  var stream=At(m,"streamSettings") as Map;
  var transport=At(m,"transport") as Map;
  string network=forced=="vmess"?Val(m,"net"):Val(m,"network");
  if(stream!=null)network=Val(stream,"network");
  if(transport!=null)network=Val(transport,"type");
  var settings=At(m,"settings") as Map;
  var chain=At(settings,"vnext") as IList??At(settings,"servers") as IList;
  var server=chain!=null&&chain.Count>0?chain[0] as Map:m;
  var users=At(server,"users") as IList;
  var account=users!=null&&users.Count>0?users[0] as Map:server;
  var peers=At(m,"peers") as IList;
  if(type=="wg"&&peers!=null){Require(peers.Count==1,"Нужен один Peer.");server=peers[0] as Map;}
  var host=Val(server,"server","add","address");var port=Val(server,"port","server_port");
  var q=new Map();
  if(type=="wg"||type=="awg"){
   var awg=At(m,"amnezia-wg-option") as Map;
   if(awg!=null)type="awg";
   foreach(var key in awgFields)q[key]=Val(awg??m,key);
   q["address"]=String.Join(",",new[]{Val(m,"ip","address","local_address"),Val(m,"ipv6")}.Where(x=>x!=""));
   q["publickey"]=Val(server,"public-key","public_key","peer_public_key","publickey");
   q["psk"]=Val(server,"pre-shared-key","pre_shared_key","presharedkey");
   q["allowedips"]=Val(server,"allowed-ips","allowed_ips","allowedips");
   q["keepalive"]=Val(server,"persistent-keepalive","persistent_keepalive_interval","persistentkeepalive");
   q["mtu"]=Val(m,"mtu");q["reserved"]=Val(server,"reserved");
   return Link(type,Val(m,"private-key","private_key","privatekey"),host,port,q,title);
  }
  var tls=At(m,"tls") as Map??At(stream,"tlsSettings") as Map;
  var reality=At(m,"reality-opts") as Map??At(tls,"reality") as Map??At(stream,"realitySettings") as Map;
  string security=stream!=null?Val(stream,"security"):Val(m,"tls");
  if(reality!=null&&Val(reality,"enabled")!="false"){
   security="reality";q["pbk"]=Val(reality,"public-key","public_key","publicKey","password");
   q["sid"]=Val(reality,"short-id","short_id","shortId");
  }else if(security.Equals("true",StringComparison.OrdinalIgnoreCase)||Val(tls,"enabled").Equals("true",StringComparison.OrdinalIgnoreCase))security="tls";
  else if(security.Equals("false",StringComparison.OrdinalIgnoreCase))security="none";
  var tr=transport??At(m,network+"-opts") as Map??At(stream,network+"Settings") as Map;
  string sni=Val(m,"sni","servername");
  if(sni=="")sni=Val(reality??tls,"server_name","serverName");
  q["sni"]=sni;q["security"]=security;q["type"]=network;
  q["fp"]=Val(m,"fp","client-fingerprint");
  if((string)q["fp"]=="")q["fp"]=Val(At(tls,"utls") as Map??tls,"fingerprint");
  q["alpn"]=Val(tls??m,"alpn");
  q["path"]=Val(tr??m,"path");q["host"]=Val(tr??m,"host");
  if((string)q["host"]=="")q["host"]=Val(At(tr,"headers") as Map,"Host","host");
  q["serviceName"]=Val(tr??m,"grpc-service-name","service_name","serviceName");
  if(network=="grpc"&&(string)q["serviceName"]=="")q["serviceName"]=Val(m,"path");
  q["mode"]=Val(tr,"mode");
  string user=Val(account,"id","uuid");
  if(type=="vmess"){
   q["scy"]=Val(account,"scy","cipher","security");q["aid"]=Val(account,"aid","alterId","alter_id");
  }else if(type=="vless"){
   q["flow"]=Val(account,"flow");q["encryption"]=Val(account,"encryption");
  }else if(type=="ss"){
   user=Val(server,"cipher","method")+":"+Val(server,"password");
   if(Val(server,"plugin")!="")throw new FormatException();
  }else if(type=="hy2"){
   user=Val(m,"password","auth");var obfs=At(m,"obfs") as Map;
   q["obfs"]=obfs==null?Val(m,"obfs"):Val(obfs,"type");
   q["obfs-password"]=obfs==null?Val(m,"obfs-password"):Val(obfs,"password");
  }else if(type=="trojan")user=Val(server,"password");
  else{
   user=Val(server,"username","user");if(user!="")user+=":"+Val(server,"password","pass");
  }
  return Link(type,user,host,port,q,title);
 }
 static string WireIni(string raw){
  var node=new Map();int peers=0;
  foreach(string line in raw.Split('\n')){
   var text=line.Split('#',';')[0].Trim();
   if(text==""||text.Equals("[Interface]",StringComparison.OrdinalIgnoreCase))continue;
   if(text.Equals("[Peer]",StringComparison.OrdinalIgnoreCase)){peers++;continue;}
   string[] pair=text.Split(new[]{'='},2);
   if(pair.Length!=2)continue;
   string key=pair[0].Trim().ToLowerInvariant(),v=pair[1].Trim();
   if(key=="endpoint"){
    var endpoint=new Uri("wg://"+v);node["server"]=endpoint.DnsSafeHost;node["port"]=endpoint.Port;
   }else if((key=="address"||key=="allowedips")&&node.ContainsKey(key))node[key]=node[key]+","+v;
   else node[key]=v;
  }
  Require(peers==1,"Поддерживается конфигурация с одним Peer.");
  return ConfigLink(node,awgFields.Any(k=>node.ContainsKey(k))?"awg":"wg");
 }
 static IEnumerable<string> StructuredLinks(object data){
  var list=data as IList??new object[]{data};
  foreach(object obj in list){
   if(obj is string){yield return (string)obj;continue;}
   var map=obj as Map;
   if(map==null)continue;
   var nodes=At(map,"proxies") as IList??At(map,"outbounds") as IList??At(map,"servers") as IList;
   var endpoints=At(map,"endpoints") as IList;
   if(nodes!=null||endpoints!=null){
    foreach(var item in (nodes??new object[0]).Cast<object>().Concat((endpoints??new object[0]).Cast<object>())){
     if(!(item is Map))continue;
     string key;try{key=ConfigLink((Map)item,At(map,"servers")!=null?"ss":null);}catch(Exception){continue;}
     yield return key;
    }
   }else{
    string key;try{key=ConfigLink(map,map.ContainsKey("add")&&map.ContainsKey("id")?"vmess":null);}catch(Exception){continue;}
    yield return key;
   }
  }
 }
 static List<string> ImportNodes(string raw){
  raw=raw.Trim().TrimStart('\ufeff').Trim();
  Require(raw.Length<=1048576,"Подписка больше 1 МБ.");
  if(!raw.Contains("://")&&!raw.Contains(":")&&!raw.Contains("[")){
   try{raw=Un64(raw).Trim().TrimStart('\ufeff').Trim();}
   catch(Exception){throw new FormatException("Не удалось прочитать подписку или Base64.");}
  }
  IEnumerable<string> nodes;
  try{
   if(Regex.IsMatch(raw,@"(?im)^\s*\[Interface\]"))nodes=new[]{WireIni(raw)};
   else if(raw.StartsWith("{")||raw.StartsWith("["))nodes=StructuredLinks(new System.Web.Script.Serialization.JavaScriptSerializer{MaxJsonLength=1048576,RecursionLimit=32}.DeserializeObject(raw));
   else if(Regex.IsMatch(raw,@"(?m)^\s*proxies\s*:"))nodes=StructuredLinks(YamlData(raw));
   else nodes=raw.Split('\r','\n');
  }catch(Exception){throw new FormatException("Не удалось прочитать конфигурацию. Проверьте формат и параметры сервера.");}
  var result=new List<string>();var seen=new HashSet<string>();
  foreach(string rawLink in nodes){
   if(result.Count>=500)break;
   try{
    string link=CanonicalLink(rawLink);
    if(seen.Add(link)&&ValidNode(link))result.Add(link);
   }catch(Exception){}
  }
  Require(result.Count>0,"В подписке нет поддерживаемых серверов. Проверьте формат и параметры подключения.");
  return result;
 }
 static bool ValidNode(string link){
  // Parsing must not replace the active XHTTP session on a subscription refresh.
  var oldStream=xstream;string host=xhost,id=xid,oldLabel=label;int port=xport;
  try{ParseOutbound(link);return true;}
  catch(Exception){return false;}
  finally{xstream=oldStream;xhost=host;xid=id;xport=port;label=oldLabel;}
 }
}
