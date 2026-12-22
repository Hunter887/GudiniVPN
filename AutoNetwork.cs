using System;
using System.IO;
using System.Linq;
using System.Collections;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows.Controls;
using Microsoft.Win32;

partial class Gudini {
 enum NetworkKind { Unknown, Private, Public, Domain }
 sealed class NetworkPlan {
  public NetworkKind kind;
  public bool useProxy,allowFallback;
  public string reason;
  public string Summary {
   get {
    var name=kind==NetworkKind.Domain?"Доменная сеть":kind==NetworkKind.Private?"Частная сеть":kind==NetworkKind.Public?"Общедоступная сеть":"Сеть не определена";
    return name+" · "+(useProxy?"Системный прокси":"TUN")+" · LAN выключен. "+reason;
   }
  }
 }
 static NetworkKind DetectNetwork(){
  // NLM_ENUM_NETWORK_CONNECTED. Ignore disconnected and local-only virtual adapters.
  object manager=null,networks=null;
  try{
   manager=Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("DCB00C01-570F-4A9B-8D69-199FDBA5723B")));
   networks=((dynamic)manager).GetNetworks(1);
   var kinds=new List<int>();
   foreach(object item in (IEnumerable)networks){
    try{
     int connectivity=(int)((dynamic)item).GetConnectivity();
     if((connectivity&0x440)!=0)kinds.Add((int)((dynamic)item).GetCategory());
    }finally{if(Marshal.IsComObject(item))Marshal.ReleaseComObject(item);}
   }
   if(kinds.Contains(2))return NetworkKind.Domain;
   if(kinds.Contains(0))return NetworkKind.Public;
   if(kinds.Contains(1))return NetworkKind.Private;
  }catch(Exception e){Failure("Профиль сети Windows",e);}
  finally{
   if(networks!=null&&Marshal.IsComObject(networks))Marshal.ReleaseComObject(networks);
   if(manager!=null&&Marshal.IsComObject(manager))Marshal.ReleaseComObject(manager);
  }
  return NetworkKind.Unknown;
 }
 const string InternetSettings=@"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
 static bool HasProxySettings(RegistryKey key){
  if(key==null||Convert.ToInt32(key.GetValue("AutoDetect",0))!=0||Convert.ToInt32(key.GetValue("ProxyEnable",0))!=0||
     !String.IsNullOrWhiteSpace(key.GetValue("AutoConfigURL") as string))return true;
  using(var connections=key.OpenSubKey("Connections")){
   var profile=connections==null?null:connections.GetValue("DefaultConnectionSettings") as byte[];
   // Explicit proxy, PAC URL or automatic discovery (WPAD).
   if(profile!=null&&(profile.Length<12||(profile[8]&14)!=0))return true;
  }
  return false;
 }
 static bool ProxyProtected(){
  try{
   foreach(var hive in new[]{Registry.CurrentUser,Registry.LocalMachine}){
    using(var policy=hive.OpenSubKey(@"Software\Policies\Microsoft\Internet Explorer\Control Panel"))
     if(policy!=null&&Convert.ToInt32(policy.GetValue("Proxy",0))!=0)return true;
    using(var policy=hive.OpenSubKey(@"Software\Policies\Microsoft\Windows\CurrentVersion\Internet Settings"))
     if(policy!=null&&(Convert.ToInt32(policy.GetValue("ProxySettingsPerUser",1))==0||
       new[]{"ProxyServer","ProxyEnable","AutoConfigURL","AutoDetect"}.Any(name=>policy.GetValue(name)!=null)))return true;
   }
   using(var key=Registry.CurrentUser.OpenSubKey(InternetSettings))return HasProxySettings(key);
  }catch(Exception){return true;}
 }
 static NetworkPlan ChooseNetwork(NetworkKind kind,bool admin,bool managed,bool kill,bool custom){
  var p=new NetworkPlan{kind=kind};
  if(kill||custom)p.reason=kill?"Для Kill Switch нужен TUN.":"Для правил нужен TUN.";
  else if(managed)p.reason="Сохраняем настройки прокси Windows.";
  else if(kind==NetworkKind.Unknown)p.reason="Сохраняем настройки Windows.";
  else{
   p.useProxy=kind==NetworkKind.Domain||!admin;
   p.allowFallback=!p.useProxy;
   p.reason=p.useProxy?"Только приложения с поддержкой прокси Windows.":"Если TUN не заработает, проверим системный прокси.";
  }
  return p;
 }
 static byte AutomaticFlags(byte manual,NetworkPlan plan){
  // Preserve DNS, retry and Kill Switch. Never forward a stored LAN bit.
  return (byte)((manual&60)|(plan.useProxy?2:1)|((plan.allowFallback||plan.useProxy)?128:0));
 }
 static NetworkPlan InspectNetwork(bool kill,bool custom){
  return ChooseNetwork(DetectNetwork(),IsAdmin(),ProxyProtected(),kill,custom);
 }
 static NetworkPlan preview;
 static int previewRevision;
 static async void PreviewNetwork(){
  int revision=++previewRevision;
  if(!Net.AutoNetwork||running||stopping||testing)return;
  bool kill=Net.Kill,custom=ActiveRoute.custom;
  var plan=await Task.Run(()=>InspectNetwork(kill,custom));
  if(revision!=previewRevision||closing||running||stopping||!Net.AutoNetwork)return;
  preview=plan;RedrawOptions();
 }
 static NetworkPlan CurrentPlan {
  get{return running&&session!=null?session.plan:preview;}
 }
 static string NetworkLabel(){
  if(!Net.AutoNetwork)return Net.Mode();
  var plan=CurrentPlan;
  return running&&plan!=null?(plan.useProxy?"Авто · Системный прокси":"Авто · TUN"):"Авто";
 }
 static void TestNetworkDetection(){
  foreach(NetworkKind kind in Enum.GetValues(typeof(NetworkKind))){
   foreach(bool admin in new[]{true,false}){
    foreach(var locked in new[]{ChooseNetwork(kind,admin,true,false,false),ChooseNetwork(kind,admin,false,true,false),ChooseNetwork(kind,admin,false,false,true)})
     Require(!locked.useProxy&&!locked.allowFallback,"protected network");
   }
  }
  Require(AutomaticFlags(65,ChooseNetwork(NetworkKind.Domain,true,false,false,false))==130,"domain proxy without LAN");
  Require(AutomaticFlags(66,ChooseNetwork(NetworkKind.Private,true,false,false,false))==129,"TUN with proxy fallback");
  Require(AutomaticFlags(99,ChooseNetwork(NetworkKind.Public,false,false,true,false))==33,"kill switch without proxy fallback");
  Require(AutomaticFlags(65,ChooseNetwork(NetworkKind.Domain,true,true,false,false))==1,"keep managed proxy");
  Require(ChooseNetwork(NetworkKind.Private,true,false,false,false).allowFallback,"private TUN");
  Require(ChooseNetwork(NetworkKind.Public,false,false,false,false).useProxy,"standard account");
  Require(!ChooseNetwork(NetworkKind.Unknown,false,false,false,false).useProxy,"unknown network");
  var legacy=json.Deserialize<NetworkOptions>("{\"Tun\":false,\"Proxy\":true,\"Lan\":true}");
  legacy.Normalize();Require(!legacy.AutoNetwork&&legacy.Proxy&&legacy.Lan,"preserve manual choices");
  legacy.AutoNetwork=true;legacy.Normalize();Require(!legacy.Lan&&legacy.Tun&&!legacy.Proxy,"automatic local only");
  string fixture=@"Software\GudiniTest-"+Guid.NewGuid().ToString("N");
  Require(testing,"isolated proxy tests");
  using(var key=Registry.CurrentUser.CreateSubKey(fixture)){
   try{
    key.SetValue("ProxyEnable",0);
    key.SetValue("ProxyServer","previous.invalid:8080");
    using(var scope=new ProxyScope(Registry.CurrentUser.OpenSubKey(fixture,true),true)){
     Require((string)key.GetValue("ProxyServer")==ProxyAddress,"temporary proxy");
     key.SetValue("AutoConfigURL","https://example.invalid/proxy.pac");
     key.SetValue("ProxyOverride","managed");
    }
    Require((string)key.GetValue("ProxyServer")=="previous.invalid:8080"&&(int)key.GetValue("ProxyEnable")==0,"restore proxy");
    Require((string)key.GetValue("ProxyOverride")=="managed"&&HasProxySettings(key),"keep new PAC and exceptions");
    bool blocked=false;
    try{using(var scope=new ProxyScope(Registry.CurrentUser.OpenSubKey(fixture,true),true)){}}
    catch(InvalidOperationException){blocked=true;}
    Require(blocked&&(string)key.GetValue("ProxyServer")=="previous.invalid:8080","prevent PAC override");
   }finally{Registry.CurrentUser.DeleteSubKey(fixture,false);}
  }
  var observed=Task.Run(()=>InspectNetwork(false,false)).Result;
  Log("Тест автоопределения · "+observed.Summary);
 }
}
