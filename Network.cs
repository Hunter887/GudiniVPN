using System;
using System.IO;
using System.Threading.Tasks;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using System.Linq;
using System.Collections.Generic;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Runtime.InteropServices;
using Microsoft.Win32;
using Map=System.Collections.Generic.Dictionary<string,object>;

partial class Gudini {
 const int MixedPort=7897;
 const string ProxyAddress="127.0.0.1:7897";
 public sealed class NetworkOptions {
  public bool AutoNetwork;
  public bool Tun=true,Proxy,Admin=true,Ai,Ru,Retry,Kill,Lan;
  public int Resolver;
  public void Normalize(){
   if(AutoNetwork){Tun=true;Proxy=false;Lan=false;}
   if(Tun)Proxy=false;else Kill=false;
   if(Kill)Lan=false;
   if(Resolver<0||Resolver>=resolverNames.Length)Resolver=0;
  }
  public string Mode(){return Tun?"TUN":Proxy?"Прокси":"Локальный";}
 }
 static NetworkOptions Net {get{return prefs.Network;}}
 static readonly string[] resolverNames={"Авто","Cloudflare","Google","Яндекс","Системный"};
 static readonly string[] providers={"","1.1.1.1","8.8.8.8","common.dot.dns.yandex.net"};
 static int[] ResolverOrder(){
  if(Net.Resolver==4)return new[]{4};
  var order=new List<int>();
  if(Net.Resolver!=0)order.Add(Net.Resolver);
  if(Net.Ru)order.Add(3);
  order.AddRange(new[]{1,2});
  if(Net.Resolver==0)order.Add(4);
  return order.Distinct().ToArray();
 }
 static bool RequestAdmin(Preferences saved){
  return (saved==null||saved.Network==null?new NetworkOptions():saved.Network).Admin;
 }
 static bool ElevateStartup(bool startup){
  if(IsAdmin())return false;
  try{
   var saved=File.Exists(settingsFile)?json.Deserialize<Preferences>(File.ReadAllText(settingsFile)):null;
   if(!RequestAdmin(saved))return false;
   Process.Start(new ProcessStartInfo(Process.GetCurrentProcess().MainModule.FileName){UseShellExecute=true,Verb="runas",Arguments=startup?"--startup":""});
   return true;
  }catch(Exception e){Failure("Запуск от администратора",e);return false;}
 }
 static void NetworkSettings(){
  Option(1,"\uE774","Автоопределение сети","Перед подключением выбирает TUN или системный прокси. Доступ из LAN закрыт.",()=>Net.AutoNetwork,v=>{
   Net.AutoNetwork=v;Net.Normalize();preview=null;PreviewNetwork();
  });
  Option(1,"\uEA18","TUN-режим","Для всего компьютера. Требуются права администратора. Отключает системный прокси.",()=>Net.Tun,v=>{Net.Tun=v;Net.Normalize();});
  Option(1,"\uE77B","Всегда запускать от администратора","Windows запросит права при запуске Gudini. Если выключить, запрос появится при включении TUN.",()=>Net.Admin,v=>Net.Admin=v);
  Option(1,"\uE968","Системный прокси","Для приложений с настройками Windows. Отключает TUN.",()=>Net.Proxy,v=>{Net.Proxy=v;if(v)Net.Tun=false;Net.Normalize();});
  Option(1,"\uE945","AI-DNS","Google DoH через VPN для Gemini и AI Studio.",()=>Net.Ai,v=>Net.Ai=v);
  Option(1,"\uE774","RU-оптимизация","Яндекс DNS в авторежиме и определение доменов HTTP, TLS и QUIC.",()=>Net.Ru,v=>Net.Ru=v);
  options.Add(new Setting{Group=1,Icon="\uE968",Title="DNS-резолвер",Description="В режиме «Авто» при сбое DoH адрес сервера запрашивается у DNS Windows",Editor=ResolverMenu});
  Option(1,"\uE72C","Автопереподключение","Перезапуск при сбое. Проверка связи каждые 30 с.",()=>Net.Retry,v=>Net.Retry=v);
  Option(1,"\uE72E","Kill Switch","Блокировать прямой выход в интернет до отключения TUN. Отключает LAN.",()=>Net.Kill,v=>{Net.Kill=v;if(v)Net.Tun=true;Net.Normalize();});
  Option(1,"\uE839","Разрешить LAN","Прокси без пароля в частной сети. Только для доверенной сети.",()=>Net.Lan,v=>Net.Lan=v);
  ActionRow(1,"\uE839","Локальный прокси","HTTP и SOCKS5 при подключении. Нажмите адрес для копирования.",ProxyAddress,()=>{
   try{Clipboard.SetText(ProxyAddress);info.Text="Адрес прокси скопирован.";}catch{info.Text="Буфер обмена занят.";}
  });
 }
 static FrameworkElement ResolverMenu(){
  var button=new Button{Content=resolverNames[Net.Resolver]+"   ▾",MinWidth=166,Height=36};
  button.Click+=(s,e)=>{
   var menu=new ContextMenu{PlacementTarget=button,Placement=System.Windows.Controls.Primitives.PlacementMode.Bottom,
    Template=(ControlTemplate)win.FindResource("ResolverPopup"),VerticalOffset=4,MinWidth=button.ActualWidth,
    FontFamily=win.FontFamily,FontSize=14,Background=button.Background,Foreground=ColorOf("#F6F4FF"),BorderBrush=ColorOf("#45356A")};
   for(int i=0;i<resolverNames.Length;i++){
    int n=i;
    var item=new MenuItem{Header=resolverNames[i],IsChecked=Net.Resolver==i,
     Template=(ControlTemplate)win.FindResource("ResolverChoice"),Foreground=menu.Foreground,
     Background=ColorOf("#45356A"),BorderBrush=ColorOf("#CBB3FF"),Cursor=System.Windows.Input.Cursors.Hand};
    item.Click+=(o,a)=>{Net.Resolver=n;SaveSettings();RedrawOptions();};
    menu.Items.Add(item);
   }
   menu.IsOpen=true;
   if(testing){
    menu.UpdateLayout();
    var selected=(MenuItem)menu.Items[Net.Resolver];
    Require(((FrameworkElement)selected.Template.FindName("Tick",selected)).Visibility==Visibility.Visible,"DNS check mark");
    var bitmap=new System.Windows.Media.Imaging.RenderTargetBitmap((int)Math.Ceiling(menu.ActualWidth),(int)Math.Ceiling(menu.ActualHeight),96,96,System.Windows.Media.PixelFormats.Pbgra32);
    bitmap.Render(menu);
    var png=new System.Windows.Media.Imaging.PngBitmapEncoder();
    png.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(bitmap));
    using(var output=File.Create("dns-menu.png"))png.Save(output);
    menu.IsOpen=false;
   }
  };
  return button;
 }
 static IEnumerable<string> LanAddresses(){
  foreach(var adapter in NetworkInterface.GetAllNetworkInterfaces()){
   if(adapter.OperationalStatus!=OperationalStatus.Up||(adapter.NetworkInterfaceType!=NetworkInterfaceType.Ethernet&&adapter.NetworkInterfaceType!=NetworkInterfaceType.Wireless80211)||adapter.Name=="Gudini")continue;
   var config=adapter.GetIPProperties();
   if(config.GatewayAddresses.Count==0)continue;
   foreach(var addr in config.UnicastAddresses){
    var b=addr.Address.GetAddressBytes();
    if(b.Length==4&&(b[0]==10||b[0]==192&&b[1]==168||b[0]==172&&b[1]>=16&&b[1]<=31))yield return addr.Address.ToString();
   }
  }
 }
 static readonly string[] aiDomains={"gemini.google.com","aistudio.google.com","generativelanguage.googleapis.com","makersuite.google.com"};
 static string ServerPrefix(IPAddress ip){
  return ip.ToString()+(ip.AddressFamily==AddressFamily.InterNetwork?"/32":"/128");
 }
 static string NetworkConfig(Map outbound,IPAddress ip,int port){
  var input=new List<object>();
  if(Net.Tun){
   var tun=new Map{{"type","tun"},{"tag","tun"},{"interface_name","Gudini"},
    {"address",new[]{"172.29.235.1/30","fdac:4041:77::1/126"}},{"auto_route",true},{"strict_route",true},
    {"stack",remoteFallback==0?"mixed":"system"},{"mtu",remoteFallback==0?1400:1280}};
   if(remoteFallback!=0&&ip!=null)tun["route_exclude_address"]=new[]{ServerPrefix(ip)};
   input.Add(tun);
  }
  input.Add(new {type="mixed",tag="local",listen="127.0.0.1",listen_port=port});
  var rules=new List<object>();
  if(Net.Lan){
   var tags=new List<string>();
   foreach(string addr in testing?new[]{"192.168.10.8"}:LanAddresses().Distinct()){
    string tag="lan"+tags.Count;tags.Add(tag);
    input.Add(new {type="mixed",tag=tag,listen=addr,listen_port=port});
   }
   foreach(var tag in tags)rules.Add(new {type="logical",mode="and",rules=new object[]{new {inbound=tag},new {source_ip_cidr=new[]{"10.0.0.0/8","172.16.0.0/12","192.168.0.0/16"},invert=true}},action="reject"});
  }
  var outputs=new List<object>{outbound};
  if(Net.Tun)rules.Add(new {inbound="tun",port=53,action="hijack-dns"});
  bool domains=Net.Tun&&ActiveRoute.custom;
  if(Net.Ru||Net.Ai||domains)rules.Add(new {action="sniff",sniffer=new[]{"http","tls","quic"},timeout="350ms"});
  AddAccessRules(rules,outputs);
  var sets=new List<object>();
  if(domains){
   foreach(var r in ActiveRoute.entries.Where(Geo))
    sets.Add(new {type="local",format="binary",tag=GeoTag(r),path=GeoPath(r)});
   foreach(var extra in extraRoutes.Values){
    if(extra.Stream==null&&physicalAdapter!=null)extra.Output["bind_interface"]=physicalAdapter;
    outputs.Add(extra.Output);
   }
  }
  var dnsRules=new List<object>();
  var servers=new List<object>();
  int provider=remoteFallback==0?ResolverOrder()[0]:remoteFallback;
  if(provider==4)provider=1;
  servers.Add(new {type="https",tag="remote",server=provider==3?"77.88.8.8":providers[provider],tls=new {enabled=true,server_name=provider==1?"cloudflare-dns.com":provider==2?"dns.google":providers[provider]},detour="vpn"});
  servers.Add(new {type="local",tag="bootstrap"});
  if(Net.Ai){
   servers.Add(new {type="https",tag="ai",server="8.8.8.8",tls=new {enabled=true,server_name="dns.google"},detour="vpn"});
   dnsRules.Add(new {domain_suffix=aiDomains,action="route",server="ai"});
   rules.Add(new {domain_suffix=aiDomains,action="resolve",server="ai",strategy="prefer_ipv4"});
  }
  if(ip!=null)outbound["server"]=ip.ToString();
  if(Net.Tun&&remoteFallback==0&&physicalAdapter!=null)outbound["bind_interface"]=physicalAdapter;
  return json.Serialize(new {log=new {level="info"},dns=new {servers=servers,rules=dnsRules,reverse_mapping=domains,final="remote",strategy=remoteFallback!=0?"ipv4_only":"prefer_ipv4"},inbounds=input,outbounds=outputs,
   route=new {rule_set=sets,auto_detect_interface=true,default_domain_resolver="bootstrap",final="vpn",rules=rules}});
 }
}
partial class Gudini {
 static int Word(byte[] b,int i){return b[i]*256+b[i+1];}
 static int SkipDnsName(byte[] b,int pos){
  while(pos<b.Length){
   int n=b[pos++];
   if(n==0)return pos;
   if((n&192)==192)return pos+1;
   if(n>63)break;
   pos+=n;
  }
  throw new InvalidDataException();
 }
 static string physicalAdapter;
 static string OutgoingAdapter(IPAddress ip){
  try{
   // UDP Connect only selects a local route. No datagram is sent.
   using(var socket=new Socket(ip.AddressFamily,SocketType.Dgram,ProtocolType.Udp)){
    socket.Connect(ip,443);
    var local=((IPEndPoint)socket.LocalEndPoint).Address;
    foreach(var adapter in NetworkInterface.GetAllNetworkInterfaces()){
     if(adapter.Name!="Gudini"&&adapter.OperationalStatus==OperationalStatus.Up&&
        adapter.NetworkInterfaceType!=NetworkInterfaceType.Loopback&&
        adapter.GetIPProperties().UnicastAddresses.Any(a=>a.Address.Equals(local)))return adapter.Name;
    }
   }
  }catch(Exception e){Failure("Выбор сетевого адаптера",e);}
  return null;
 }
 static int remoteFallback;
 static IPAddress[] ReadAnswers(byte[] b,int kind){
  var addresses=new List<IPAddress>();
  if(b.Length<12||Word(b,0)!=0||(Word(b,2)&0x820f)!=0x8000||Word(b,4)!=1)throw new InvalidDataException();
  int pos=SkipDnsName(b,12)+4;
  for(int n=Word(b,6);n>0;n--){
   pos=SkipDnsName(b,pos);
   int length=Word(b,pos+8);
   if(pos+10+length>b.Length)throw new InvalidDataException();
   if(Word(b,pos)==kind&&Word(b,pos+2)==1&&length==(kind==1?4:16))
    addresses.Add(new IPAddress(b.Skip(pos+10).Take(length).ToArray()));
   pos+=10+length;
  }
  return addresses.Distinct().ToArray();
 }
 [DllImport(wh,EntryPoint="WinHttpSendRequest",CharSet=CharSet.Unicode,SetLastError=true)]
 static extern bool SendDnsPacket(IntPtr h,string headers,int count,[In] byte[] data,int len,int total,IntPtr context);
 static IPAddress[] Lookup(string host,int provider,int kind){
  var packet=new List<byte>{0,0,1,0,0,1,0,0,0,0,0,0};
  foreach(string label in new System.Globalization.IdnMapping().GetAscii(host.TrimEnd('.')).Split('.')){
   Require(label.Length>0&&label.Length<=63,"DNS");
   packet.Add((byte)label.Length);packet.AddRange(System.Text.Encoding.ASCII.GetBytes(label));
  }
  packet.AddRange(new byte[]{0,0,(byte)kind,0,1});
  IntPtr zero=IntPtr.Zero,client=zero,server=zero,request=zero;
  try{
   client=WinHttpOpen("Gudini/1.8.1",1,null,null,0);
   Check(client!=zero,"DNS");
   Check(WinHttpSetTimeouts(client,2500,3000,3000,3000),"DNS таймер");
   int retries=1,disable=1|2|4;
   WinHttpSetOption(client,4,ref retries,4);
   server=WinHttpConnect(client,providers[provider],443,0);
   Check(server!=zero,"DNS сервер");
   request=WinHttpOpenRequest(server,"POST","/dns-query",null,null,zero,0x800000);
   Check(request!=zero,"DNS запрос");
   Check(WinHttpSetOption(request,63,ref disable,4),"DNS политика");
   const string headers="Content-Type: application/dns-message\r\nAccept: application/dns-message\r\n";
   Check(SendDnsPacket(request,headers,headers.Length,packet.ToArray(),packet.Count,packet.Count,zero),"DNS отправка");
   Check(WinHttpReceiveResponse(request,zero),"DNS ответ");
   if(Field(request,19,null)!="200")throw new InvalidDataException();
   using(var data=new MemoryStream()){
    byte[] buf=new byte[4096];int n;
    while(true){
     Check(WinHttpReadData(request,buf,buf.Length,out n),"DNS чтение");
     if(n==0)break;
     if(data.Length+n>65535)throw new InvalidDataException();
     data.Write(buf,0,n);
    }
    return ReadAnswers(data.ToArray(),kind);
   }
  }finally{
   if(request!=zero)WinHttpCloseHandle(request);
   if(server!=zero)WinHttpCloseHandle(server);
   if(client!=zero)WinHttpCloseHandle(client);
  }
 }
 static IPAddress[] ServerIps(string host){
  IPAddress ip;
  if(IPAddress.TryParse(host,out ip))return new[]{ip};
  foreach(int provider in ResolverOrder()){
   if(provider==4){
    Log("DNS сервера | "+(Net.Resolver==0?"резервный DNS Windows":"DNS Windows"));
    var all=Dns.GetHostAddresses(host).OrderBy(a=>a.AddressFamily==AddressFamily.InterNetwork?0:1).ToArray();
    if(all.Length>0)return all;
    break;
   }
   try{
    var answers=Lookup(host,provider,1);
    if(answers.Length==0)answers=Lookup(host,provider,28);
    if(answers.Length>0)return answers;
   }catch(Exception e){Failure("DNS "+resolverNames[provider],e);}
  }
  throw new SocketException(11001);
 }
 [DllImport("wininet.dll")]static extern bool InternetSetOption(IntPtr h,int option,IntPtr data,int length);
 sealed class ProxyScope:IDisposable {
  readonly RegistryKey key;
  readonly Dictionary<string,object> saved=new Dictionary<string,object>();
  static void Notify(){if(testing)return;InternetSetOption(IntPtr.Zero,39,IntPtr.Zero,0);InternetSetOption(IntPtr.Zero,37,IntPtr.Zero,0);}
  public ProxyScope(RegistryKey target,bool automatic=false){
   key=target;
   if(key==null)throw new UnauthorizedAccessException();
   try{
    if(automatic&&HasProxySettings(key))throw new InvalidOperationException();
    foreach(var name in new[]{"ProxyServer","ProxyOverride","AutoConfigURL","ProxyEnable"})saved[name]=key.GetValue(name);
    key.SetValue("ProxyServer",ProxyAddress);
    key.SetValue("ProxyOverride","localhost;127.*;[::1]");
    key.DeleteValue("AutoConfigURL",false);
    key.SetValue("ProxyEnable",1);
    Notify();
   }catch{Dispose();throw;}
  }
  public void Dispose(){
   try{
    if(saved.Count==4&&(string)key.GetValue("ProxyServer")==ProxyAddress){
     // Restore only values still owned by this session. Do not undo a policy change.
     foreach(var entry in saved){
      object now=key.GetValue(entry.Key);
      if(entry.Key=="AutoConfigURL"&&now!=null)continue;
      if(entry.Key=="ProxyOverride"&&!Object.Equals(now,"localhost;127.*;[::1]"))continue;
      if(entry.Key=="ProxyEnable"&&!Object.Equals(now,1))continue;
      if(entry.Value==null)key.DeleteValue(entry.Key,false);else key.SetValue(entry.Key,entry.Value);
     }
     Notify();
    }
   }finally{key.Dispose();}
  }
 }
 [DllImport("winhttp.dll",SetLastError=true)]
 static extern bool WinHttpQueryOption(IntPtr h,int option,[In,Out] byte[] value,ref int length);
 static bool TunAddress(byte[] info){
  // WINHTTP_CONNECTION_INFO on x64: DWORD plus padding, then SOCKADDR_STORAGE.
  if(info.Length<32)return false;
  int family=BitConverter.ToUInt16(info,8);
  if(family==2)return new IPAddress(info.Skip(12).Take(4).ToArray()).Equals(IPAddress.Parse("172.29.235.1"));
  if(family==23)return new IPAddress(info.Skip(16).Take(16).ToArray()).Equals(IPAddress.Parse("fdac:4041:77::1"));
  return false;
 }
 static bool ProbeSite(string site,bool tun,out string failure){
  failure=null;
  IntPtr zero=IntPtr.Zero,client=zero,server=zero,request=zero;
  string mode=tun?"TUN":"прокси";
  try{
   client=WinHttpOpen("Gudini/1.8.1",tun?1:3,tun?null:ProxyAddress,null,0);
   Check(client!=zero,"сеанс проверки",false);
   Check(WinHttpSetTimeouts(client,2500,3000,3000,4000),"таймер",false);
   int retries=1;
   WinHttpSetOption(client,4,ref retries,4);
   server=WinHttpConnect(client,site,443,0);
   Check(server!=zero,"проверка HTTPS",false);
   request=WinHttpOpenRequest(server,"GET","/generate_204",null,null,zero,0x800000);
   Check(request!=zero,"проверка HTTPS",false);
   int disable=1|2|4;
   Check(WinHttpSetOption(request,63,ref disable,4),"политика запроса",false);
   Check(WinHttpSendRequest(request,null,0,zero,0,0,zero),"проверка отправки",false);
   Check(WinHttpReceiveResponse(request,zero),"проверка ответа",false);
   string status=Field(request,19,null,false);
   if(status!="204"){failure="HTTPS через "+mode+" | HTTP "+status;return false;}
   if(!tun)return true;
   int size=264;
   var buffer=new byte[size];
   BitConverter.GetBytes(size).CopyTo(buffer,0);
   Check(WinHttpQueryOption(request,93,buffer,ref size),"маршрут TUN",false);
   if(TunAddress(buffer))return true;
   failure="Проверка TUN | маршрут вне адаптера";
   return false;
  }catch(WinHttpFailure e){failure="ОШИБКА | WinHTTP | проверка "+mode+" | "+e.Code;return false;}
  catch(Exception e){failure="ОШИБКА | Проверка "+mode+" | "+e.GetType().Name;return false;}
  finally{
   if(request!=zero)WinHttpCloseHandle(request);
   if(server!=zero)WinHttpCloseHandle(server);
   if(client!=zero)WinHttpCloseHandle(client);
  }
 }
 static bool CheckSites(Func<string,bool> probe){
  var pending=new List<Task<bool>>{
   Task.Run(()=>probe("www.gstatic.com")),Task.Run(()=>probe("cp.cloudflare.com"))
  };
  var clock=Stopwatch.StartNew();
  while(pending.Count>0){
   int i=Task.WaitAny(pending.ToArray(),Math.Max(0,6000-(int)clock.ElapsedMilliseconds));
   if(i<0)break;
   if(pending[i].Result)return true;
   pending.RemoveAt(i);
  }
  return false;
 }
 static bool CheckPath(bool tun){
  // A losing probe may finish after the core is stopped. Report only completed checks from this batch.
  var errors=new System.Collections.Concurrent.ConcurrentQueue<string>();
  bool ok=CheckSites(host=>{
   string failure;
   if(ProbeSite(host,tun,out failure))return true;
   errors.Enqueue(failure);return false;
  });
  string mode=tun?"TUN":"прокси";
  if(ok)Log("HTTPS через "+mode+" | HTTP 204");
  else{
   var completed=errors.ToArray();
   foreach(string failure in completed.Distinct())Log(failure);
   if(completed.Length<2)Log("Проверка "+mode+" | истекло время ожидания");
  }
  return ok;
 }
 static bool CheckLink(){return CheckPath(Net.Tun);}
 static int VerifyLink(bool tun,Func<bool,bool> path){
  if(path(tun))return 1;
  if(tun&&path(false)){
   // The proxy can be ready before Windows finishes installing the TUN routes.
   Log("Прокси отвечает, повторная проверка TUN без перезапуска");
   System.Threading.Thread.Sleep(450);
   return path(true)?1:12;
  }
  return 11;
 }
}
partial class Gudini {
 // Matching native Windows SDK layouts for the x64 build. Filters live only in this WFP session.
 sealed class NetworkGuard:IDisposable {
  [StructLayout(LayoutKind.Explicit,Size=72)]
  struct EngineSession {[FieldOffset(32)]public uint Flags;}
  [StructLayout(LayoutKind.Explicit,Size=200)]
  struct Filter {
   [FieldOffset(16)]public IntPtr Name;
   [FieldOffset(64)]public Guid Layer;
   [FieldOffset(80)]public Guid Sublayer;
   [FieldOffset(112)]public uint Count;
   [FieldOffset(120)]public IntPtr Conditions;
   [FieldOffset(128)]public uint Action;
  }
  [StructLayout(LayoutKind.Explicit,Size=40)]
  struct Condition {
   [FieldOffset(0)]public Guid Field;
   [FieldOffset(16)]public uint Match;
   [FieldOffset(24)]public uint Type;
   [FieldOffset(32)]public long Value;
  }
  [DllImport("fwpuclnt.dll")]static extern uint FwpmEngineOpen0(IntPtr server,uint auth,IntPtr identity,ref EngineSession session,out IntPtr engine);
  [DllImport("fwpuclnt.dll")]static extern uint FwpmEngineClose0(IntPtr engine);
  [DllImport("fwpuclnt.dll")]static extern uint FwpmTransactionBegin0(IntPtr engine,uint flags);
  [DllImport("fwpuclnt.dll")]static extern uint FwpmTransactionCommit0(IntPtr engine);
  [DllImport("fwpuclnt.dll")]static extern uint FwpmFilterAdd0(IntPtr engine,ref Filter filter,IntPtr security,out ulong id);
  IntPtr engine;
  static void Check(uint code){if(code!=0)throw new System.ComponentModel.Win32Exception(unchecked((int)code));}
  static Condition Address(string field,IPAddress addr,List<IntPtr> buffers){
   var bytes=addr.GetAddressBytes();
   var condition=new Condition{Field=new Guid(field),Match=11,Type=3};
   if(bytes.Length==4)condition.Value=(uint)IPAddress.NetworkToHostOrder(BitConverter.ToInt32(bytes,0));
   else{
    var p=Marshal.AllocHGlobal(16);buffers.Add(p);Marshal.Copy(bytes,0,p,16);
    condition.Type=11;condition.Value=p.ToInt64();
   }
   return condition;
  }
  void Block(bool v6,IPAddress server,int port){
   var buffers=new List<IntPtr>();
   try{
    var conditions=new[]{
     new Condition{Field=new Guid("632ce23b-5167-435c-86d7-e903684aa80c"),Match=9,Type=3,Value=1},
     Address("d9ee00de-c1ef-4617-bfe3-ffd8f5a08957",IPAddress.Parse(v6?"fdac:4041:77::1":"172.29.235.1"),buffers),
     new Condition()
    };
    bool same=v6==(server.AddressFamily==AddressFamily.InterNetworkV6);
    var filter=new Filter{
     Name=Marshal.StringToHGlobalUni("Gudini Kill Switch"),
     Layer=new Guid(v6?"e1735bde-013f-4655-b351-a49e15762df0":"09e61aea-d214-46e2-9b21-b26b0b2f28c8"),
     Sublayer=new Guid("eebecc03-ced4-4380-819a-2734397b2b74"),Action=0x1001,Count=same?3u:2u};
    buffers.Add(filter.Name);
    filter.Conditions=Marshal.AllocHGlobal(120);buffers.Add(filter.Conditions);
    if(same)conditions[2]=Address("b235ae9a-1d64-49b8-a44c-5ff3d9095045",server,buffers);
    for(int pass=0;pass<(same?2:1);pass++){
     if(pass==1)conditions[2]=new Condition{Field=new Guid("c35a604d-d22b-4e1a-91b4-68f674ee674b"),Match=11,Type=2,Value=port};
     for(int i=0;i<filter.Count;i++)Marshal.StructureToPtr(conditions[i],IntPtr.Add(filter.Conditions,i*40),false);
     ulong id;Check(FwpmFilterAdd0(engine,ref filter,IntPtr.Zero,out id));
    }
   }finally{foreach(var p in buffers)Marshal.FreeHGlobal(p);}
  }
  public NetworkGuard(IPAddress endpoint,int port){
   var session=new EngineSession{Flags=1};
   Check(FwpmEngineOpen0(IntPtr.Zero,10,IntPtr.Zero,ref session,out engine));
   try{
    Check(FwpmTransactionBegin0(engine,0));
    Block(false,endpoint,port);Block(true,endpoint,port);
    Check(FwpmTransactionCommit0(engine));
   }catch{Dispose();throw;}
  }
  public void Dispose(){if(engine!=IntPtr.Zero){FwpmEngineClose0(engine);engine=IntPtr.Zero;}}
 }
}
partial class Gudini {
 static void TestNetwork(){
  TestNetworkDetection();
  Require(RequestAdmin(null)&&RequestAdmin(json.Deserialize<Preferences>("{}")),"default elevation");
  var regular=new Preferences();regular.Network.Admin=false;
  Require(!RequestAdmin(json.Deserialize<Preferences>(json.Serialize(regular))),"saved elevation opt-out");
  category=1;ShowOptions();win.UpdateLayout();RenderExample("network.png");
  var previousNetwork=prefs.Network;
  prefs.Network=new NetworkOptions();
  try{
   var automatic=options.Single(x=>x.Title=="Автоопределение сети");
   automatic.Write(true);preview=ChooseNetwork(NetworkKind.Domain,true,false,false,false);
   ApplySettings();ShowOptions();win.UpdateLayout();RenderExample("network-auto.png");
   Require(Net.AutoNetwork&&!Net.Lan&&preview.useProxy,"automatic switch");
   automatic.Write(false);Require(!Net.AutoNetwork,"manual switch");
  }finally{prefs.Network=previousNetwork;preview=null;ApplySettings();ShowOptions();win.UpdateLayout();}
  var viewer=Find<ScrollViewer>("SettingsScroll");
  viewer.ScrollToVerticalOffset(375);win.UpdateLayout();RenderExample("network-more.png");
  var resolverButton=optionsPanel.Children.OfType<Border>().Select(row=>row.Child).OfType<DockPanel>()
   .SelectMany(row=>row.Children.OfType<Button>()).Single(b=>b.Content.ToString().EndsWith("▾"));
  resolverButton.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  var saved=prefs.Network;
  var oldStream=xstream;
  var oldLabel=label;
  const string sample="vless://11111111-2222-4444-8888-555555555555@example.org:443?security=tls&type=";
  try{
   prefs.Network=new NetworkOptions{Proxy=true,Tun=false,Ai=true,Ru=true};
   Net.Normalize();
   Require(!Net.Tun&&Net.Proxy&&ResolverOrder().SequenceEqual(new[]{3,1,2,4}),"proxy mode");
   Net.Resolver=2;Require(!ResolverOrder().Contains(4),"explicit DoH");
   Net.Resolver=4;Require(ResolverOrder().SequenceEqual(new[]{4})&&ServerIps("localhost").Any(IPAddress.IsLoopback),"Windows DNS");
   Net.Resolver=0;Net.Ru=false;
   Require(ResolverOrder().SequenceEqual(new[]{1,2,4}),"auto DNS fallback");
   Net.Ru=true;
   var ip=IPAddress.Parse("192.0.2.1");
   foreach(bool tun in new[]{false,true}){
    Net.Tun=tun;Net.Normalize();
    Require(Net.Proxy!=tun,"TUN exclusive");
    foreach(var transport in new[]{"tcp","grpc","xhttp"}){
     var cfg=Parse(sample+transport,ip);
     if(transport=="xhttp")PrepareX(ref cfg,ip);
     Require(cfg.Contains("mixed")&&cfg.Contains("gemini.google.com")&&cfg.Contains("77.88.8.8")&&cfg.Contains("auto_route")==tun,"network configuration");
     using(var check=Launch("check",cfg)){check.WaitForExit();Require(check.ExitCode==0,"network "+transport+" "+tun);}
    }
   }
   Net.Lan=true;
   string lan=Parse(sample+"tcp",ip);
   Require(lan.Contains("192.168.10.8")&&lan.Contains("source_ip_cidr"),"LAN restricted");
   using(var check=Launch("check",lan)){check.WaitForExit();Require(check.ExitCode==0,"LAN configuration");}
   Net.Kill=Net.Lan=true;Net.Normalize();Require(!Net.Lan,"guard and LAN");
   Net.Tun=false;Net.Normalize();Require(!Net.Kill,"guard needs TUN");
   var reply=new byte[]{0,0,129,128,0,1,0,1,0,0,0,0,1,97,0,0,1,0,1,192,12,0,1,0,1,0,0,0,60,0,4,192,0,2,1};
   Require(ip.Equals(ReadAnswers(reply,1).Single()),"DoH reply");
   reply[7]=2;
   var multiple=reply.Concat(new byte[]{192,12,0,1,0,1,0,0,0,60,0,4,192,0,2,2}).ToArray();
   Require(ReadAnswers(multiple,1).Length==2,"multiple addresses");
   var routeInfo=new byte[264];
   routeInfo[8]=2;
   IPAddress.Parse("172.29.235.1").GetAddressBytes().CopyTo(routeInfo,12);
   Require(TunAddress(routeInfo),"TUN IPv4");
   routeInfo[12]=10;Require(!TunAddress(routeInfo),"reject direct");
   routeInfo[8]=23;
   IPAddress.Parse("fdac:4041:77::1").GetAddressBytes().CopyTo(routeInfo,16);
   Require(TunAddress(routeInfo),"TUN IPv6");
   Require(!CheckSites(host=>false)&&CheckSites(host=>host=="cp.cloudflare.com"),"reachability fallback");
   Require(VerifyLink(true,t=>!t)==12&&VerifyLink(true,t=>false)==11&&VerifyLink(true,t=>t)==1,"TUN verification");
   int checks=0;
   Require(VerifyLink(true,t=>!t||++checks==2)==1&&checks==2,"TUN delayed readiness");
   Require(VerifyLink(false,t=>!t)==1&&VerifyLink(false,t=>false)==11,"proxy verification");
   Net.Tun=true;remoteFallback=2;
   physicalAdapter=NetworkInterface.GetAllNetworkInterfaces().Where(a=>a.OperationalStatus==OperationalStatus.Up&&a.NetworkInterfaceType!=NetworkInterfaceType.Loopback).Select(a=>a.Name).FirstOrDefault();
   try{
    foreach(var address in new[]{ip,IPAddress.Parse("2001:db8::1")})
    foreach(string transport in new[]{"tcp","grpc","xhttp"}){
     string retry=Parse(sample+transport,address);
     if(transport=="xhttp")PrepareX(ref retry,address);
     Require(!retry.Contains("bind_interface")&&retry.Contains("route_exclude_address")&&retry.Contains(ServerPrefix(address)),"server route");
     Require(retry.Contains("1280")&&retry.Contains("8.8.8.8")&&retry.Contains("strict_route"),"fallback route settings");
     using(var check=Launch("check",retry)){check.WaitForExit();Require(check.ExitCode==0,"TUN compatibility "+transport);}
    }
   }finally{remoteFallback=0;physicalAdapter=null;Net.Tun=false;}
   var listener=new TcpListener(IPAddress.Loopback,0);listener.Start();
   int port=((IPEndPoint)listener.LocalEndpoint).Port;
   try{
    var route=new PingRoute(IPAddress.Loopback,NetworkInterface.GetAllNetworkInterfaces().First(n=>n.NetworkInterfaceType==NetworkInterfaceType.Loopback).Name);
    Require(Task.Run(()=>Echo("unused.invalid",route,port,true)).Result>0,"direct TCP to session IP");
    Require(Task.Run(()=>Echo("unused.invalid",new PingRoute(IPAddress.Loopback,"Gudini"),port,true)).Result<0,"reject virtual adapter");
   }finally{listener.Stop();}
   try{
    Launch("run",Parse(sample+"tcp",ip,port));
    WaitUi(()=>ready||proc.HasExited);
    Require(ready,"mixed start");
    using(var client=new TcpClient("127.0.0.1",port)){
     client.ReceiveTimeout=2500;
     var stream=client.GetStream();stream.Write(new byte[]{5,1,0},0,3);
     Require(stream.ReadByte()==5&&stream.ReadByte()==0,"SOCKS handshake");
    }
   }finally{ReleaseCores();}
  }finally{prefs.Network=saved;xstream=oldStream;label=oldLabel;}
 }
}
