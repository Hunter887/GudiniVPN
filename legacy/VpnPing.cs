using System;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Net.NetworkInformation;
using System.Net.Security;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Diagnostics;
using System.Linq;
using System.Collections.Generic;
using Map=System.Collections.Generic.Dictionary<string,object>;

partial class Gudini {
 // A measurement owns only its transient loopback listener. It never writes a
 // configuration to disk, sets a Windows proxy or installs routes.
 sealed class PingBatch:IDisposable {
  readonly Dictionary<string,FileStream> pinned=new Dictionary<string,FileStream>();
  readonly bool reuse=Method==1;
  readonly int stamp=revision;
  public int Tcp(string host,int port,PingRoute route,bool active,int timeout){
   IPAddress address;
   if(active&&route!=null)address=route.Target;
   else if(!IPAddress.TryParse(host,out address)){
    var dns=Dns.GetHostAddressesAsync(host);
    if(!dns.Wait(2500)||!Valid)return -1;
    address=dns.Result.OrderBy(a=>a.AddressFamily==AddressFamily.InterNetwork?0:1).First();
   }
   using(var client=new TcpClient(address.AddressFamily)){
    IPInterfaceProperties props=null;
    if(route!=null){
     var adapter=NetworkInterface.GetAllNetworkInterfaces().FirstOrDefault(n=>n.Name==route.Adapter&&n.Name!="Gudini"&&n.OperationalStatus==OperationalStatus.Up);
     if(adapter==null)return -3;
     props=adapter.GetIPProperties();
     bool v4=address.AddressFamily==AddressFamily.InterNetwork;
     int index=v4?props.GetIPv4Properties().Index:props.GetIPv6Properties().Index;
     if(index<=0)return -3;
     client.Client.SetSocketOption(v4?SocketOptionLevel.IP:SocketOptionLevel.IPv6,(SocketOptionName)31,v4?IPAddress.HostToNetworkOrder(index):index);
    }
    var watch=Stopwatch.StartNew();
    var attempt=client.ConnectAsync(address,port);
    while(!attempt.Wait(100))if(!Valid||watch.ElapsedMilliseconds>=timeout)return -1;
    watch.Stop();
    if(!Valid||watch.ElapsedMilliseconds>timeout)return -1;
    if(props!=null&&!props.UnicastAddresses.Any(a=>a.Address.Equals(((IPEndPoint)client.Client.LocalEndPoint).Address)))return -3;
    return (int)watch.ElapsedMilliseconds;
   }
  }
  public bool Valid {get{return stamp==revision&&!closing;}}
  public void Dispose(){foreach(var f in pinned.Values)f.Dispose();}
  string Engine(bool x,bool wg){
   lock(pinned){
    string kind=wg?"mihomo":x?"xray":"sing-box";
    if(pinned.ContainsKey(kind))return pinned[kind].Name;
    string file=wg?BridgeFile():x?Path.Combine(Path.GetDirectoryName(core),"xray.exe"):core;
    var pin=File.OpenRead(file);
    try{
     if(!wg)UpdateWorker.Verify(file,(x?"1CA7A2CF61BA2C5D20B21A80D405B57933939751081CB289F07BD8DDF7CC3185":"3B05BED4DCBFCAF2CEA3DE786486D8BCC0354582B104A31DB67C3A7C27FF9B2C").ToLowerInvariant());
     pinned.Add(kind,pin);
     return file;
    }catch{pin.Dispose();throw;}
   }
  }
  public int Run(string raw,string adapter,bool active,int timeout){
   if(!Valid)return -1;
   if(active)return Reliable((site,limit)=>Request(MixedPort,null,site,limit),timeout);
   var outbound=ParseOutbound(raw);
   bool x=xstream!=null,wg=(string)outbound["type"]=="wg-bridge";
   string host=(string)outbound["server"];
   IPAddress address;
   if(!IPAddress.TryParse(host,out address)){
    var dns=Dns.GetHostAddressesAsync(host);
    if(!dns.Wait(2500)||!Valid)return -1;
    address=dns.Result.OrderBy(a=>a.AddressFamily==AddressFamily.InterNetwork?0:1).First();
   }
   outbound["server"]=address.ToString();
   var local=Meter.Create();
   int port=local.port;
   string pass=local.secret;
   var config=Config(outbound,adapter,port,pass,x,wg);
   string file=Engine(x,wg);
   if(!Valid)return -1;
   var start=new ProcessStartInfo(file,wg?"-d . -f -":x?"run -config stdin:":"run -c stdin --disable-color"){
    WorkingDirectory=Path.GetDirectoryName(file),UseShellExecute=false,CreateNoWindow=true,
    RedirectStandardInput=true,RedirectStandardOutput=true,RedirectStandardError=true};
   using(var child=Process.Start(start)){
    try{
     lock(pingJobLock)ProtectChild(child);
     child.BeginOutputReadLine();child.BeginErrorReadLine();
     var bytes=Encoding.UTF8.GetBytes(config);
     child.StandardInput.BaseStream.Write(bytes,0,bytes.Length);
     child.StandardInput.Close();
     var wait=Stopwatch.StartNew();
     while(Valid&&!child.HasExited&&wait.ElapsedMilliseconds<4000){
      try{using(var c=new TcpClient("127.0.0.1",port))break;}
      catch(SocketException){Thread.Sleep(35);}
     }
     if(!Valid||child.HasExited||wait.ElapsedMilliseconds>=4000)return -1;
     return Reliable((site,limit)=>Valid&&!child.HasExited?Request(port,pass,site,limit):-1,timeout);
    }finally{
     try{if(!child.HasExited)child.Kill();child.WaitForExit(1500);}catch{}
    }
   }
  }
  static string Config(Map node,string adapter,int port,string pass,bool x,bool wg){
   if(wg){
    node["type"]="wireguard";node["name"]="probe";node["port"]=node["server_port"];node["udp"]=true;
    node.Remove("tag");node.Remove("server_port");
    if(!String.IsNullOrEmpty(adapter))node["interface-name"]=adapter;
    return json.Serialize(new Map{{"port",port},{"bind-address","127.0.0.1"},{"allow-lan",false},
     {"authentication",new[]{"gudini:"+pass}},{"mode","rule"},{"log-level","silent"},{"ipv6",true},
     {"proxies",new[]{node}},{"rules",new[]{"MATCH,probe"}},{"profile",new Map{{"store-selected",false}}}});
   }
   if(x){
    if(!String.IsNullOrEmpty(adapter))xstream["sockopt"]=new Map{{"interface",adapter}};
    return json.Serialize(new {log=new {loglevel="none"},
     inbounds=new[]{new {listen="127.0.0.1",port=port,protocol="http",settings=new {accounts=new[]{new {user="gudini",pass=pass}}}}},
     outbounds=new[]{new {protocol="vless",settings=new {vnext=new[]{new {address=node["server"],port=xport,users=new[]{new {id=xid,encryption="none"}}}}},streamSettings=xstream}}});
   }
   if(!String.IsNullOrEmpty(adapter))node["bind_interface"]=adapter;
   return json.Serialize(new {log=new {disabled=true},inbounds=new[]{new {type="http",listen="127.0.0.1",listen_port=port,
    users=new[]{new {username="gudini",password=pass}}}},outbounds=new[]{node},route=new {final="vpn"}});
  }
  static readonly object pingJobLock=new object();
  static int Reliable(Func<string,int,int> sample,int timeout){
   const string google="www.gstatic.com",cloudflare="cp.cloudflare.com";
   string host=google;
   int ms=sample(host,timeout);
   if(ms<1){host=cloudflare;ms=sample(host,timeout);}
   if(ms>250){
    int warm=sample(host,timeout);
    if(warm>0)ms=Math.Min(ms,warm);
   }
   return ms>0?ms:-1;
  }
  static bool Response(Stream stream,int expected){
   var header=new StringBuilder();
   for(int i=0;i<16384;i++){
    int b=stream.ReadByte();if(b<0)return false;
    header.Append((char)b);
    if(i>=3&&b==10&&header[i-1]==13&&header[i-2]==10&&header[i-3]==13){
     var status=header.ToString().Split('\r')[0].Split(' ');
     return status.Length>=2&&(status[0]=="HTTP/1.1"||status[0]=="HTTP/1.0")&&status[1]==expected.ToString();
    }
   }
   return false;
  }
  static void Send(Stream stream,string data){
   byte[] bytes=Encoding.ASCII.GetBytes(data);stream.Write(bytes,0,bytes.Length);
  }
  int Request(int port,string pass,string site,int timeout){
   if(!Valid)return -1;
   try{
    var deadline=Stopwatch.StartNew();
    using(var client=new TcpClient(AddressFamily.InterNetwork))
    using(var limit=new Timer(_=>{
     if(!Valid||deadline.ElapsedMilliseconds>=timeout)try{client.Close();}catch{}
    },null,150,150)){
     client.NoDelay=true;
     client.Connect(IPAddress.Loopback,port);
     var stream=client.GetStream();
     string auth=pass==null?"":"Proxy-Authorization: Basic "+Convert.ToBase64String(Encoding.ASCII.GetBytes("gudini:"+pass))+"\r\n";
     var watch=Stopwatch.StartNew();
     Send(stream,"CONNECT "+site+":443 HTTP/1.1\r\nHost: "+site+":443\r\n"+auth+"\r\n");
     if(!Response(stream,200)||!Valid)return -1;
     using(var tls=new SslStream(stream,false)){
      tls.AuthenticateAsClient(site);
      string get="GET /generate_204 HTTP/1.1\r\nHost: "+site+"\r\nCache-Control: no-cache\r\nConnection: ";
      if(reuse){
       Send(tls,get+"keep-alive\r\n\r\n");
       if(!Response(tls,204)||!Valid||deadline.ElapsedMilliseconds>=timeout)return -1;
       watch.Restart();
      }
      Send(tls,get+"close\r\n\r\n");
      if(!Response(tls,204)||!Valid||deadline.ElapsedMilliseconds>timeout)return -1;
      return Math.Max(1,(int)watch.ElapsedMilliseconds);
     }
    }
   }catch{return -1;}
  }
  public static void Test(){
   Require(json.Deserialize<Preferences>("{}").PingMethod==1,"default VPN ping");
   var listener=new TcpListener(IPAddress.Loopback,0);
   listener.Start();
   try{
    using(var batch=new PingBatch()){
     int port=((IPEndPoint)listener.LocalEndpoint).Port;
     Require(batch.Tcp("127.0.0.1",port,null,false,1500)>=0,"TCP open");
     Require(batch.Tcp("unused.invalid",port,new PingRoute(IPAddress.Loopback,"Gudini"),true,1500)==-3,"TCP excludes own TUN");
    }
   }finally{listener.Stop();}
   var values=all.Select(n=>n.Delay).ToArray();
   int original=Method;
   foreach(int choice in new[]{0,2,1,original}){
    ChoosePing(choice);
    Require(Method==choice&&json.Deserialize<Preferences>(json.Serialize(prefs)).PingMethod==choice,"ping choice persistence");
    Require(all.All(n=>n.Delay==-2),"old delays cleared");
   }
   for(int i=0;i<values.Length;i++)all[i].Set(values[i]);
   RenderRows();Details();OpenPingMenu();
   int calls=0;
   Require(Reliable((host,t)=>++calls==1?-1:host=="cp.cloudflare.com"?54:-1,1000)==54&&calls==2,"ping fallback");
   calls=0;Require(Reliable((host,t)=>++calls==1?380:172,1000)==172&&calls==2,"ping warm");
   Require(Reliable((host,t)=>-1,1000)<0,"no TCP fallback");
   foreach(int code in new[]{200,204,302,403,502})
    using(var m=new MemoryStream(Encoding.ASCII.GetBytes("HTTP/1.1 "+code+" Test\r\n\r\n")))
     Require(Response(m,204)==(code==204),"ping HTTP status");
  }
 }
}
