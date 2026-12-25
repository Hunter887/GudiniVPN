using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Diagnostics;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Web;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Markup;
using System.Windows.Threading;
using System.Runtime.InteropServices;
using System.Collections.Generic;
using System.Text.RegularExpressions;
using Map=System.Collections.Generic.Dictionary<string,object>;

[assembly:System.Reflection.AssemblyTitle("Gudini")]
[assembly:System.Reflection.AssemblyProduct("Gudini")]
[assembly:System.Reflection.AssemblyVersion("1.8.3")]
[assembly:System.Reflection.AssemblyFileVersion("1.8.3")]
[assembly:System.Reflection.AssemblyInformationalVersion("1.8.3")]
partial class Gudini {
 [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr h,int id,ref int value,int size);
 static void ThemeWindow(){
  try{
   var h=new System.Windows.Interop.WindowInteropHelper(win).Handle;
   int dark=prefs.Light?0:1,bg=prefs.Light?0xFFF9F8:(prefs.Black?0:0x160C0D);
   DwmSetWindowAttribute(h,20,ref dark,4);
   DwmSetWindowAttribute(h,35,ref bg,4);
  }catch{}
 }

 static string core=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,@"core\sing-box.exe");
#if PORTABLE
 static readonly string dataFolder=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"Data");
 const string Edition="Portable";
#else
 static readonly string dataFolder=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"LumaVPN");
 const string Edition="Windows";
#endif
 static string file=Path.Combine(dataFolder,"profile.bin");
 static Window win;
 static TextBlock info,state,server,endpoint;
 static Button toggle,paste;
 static PasswordBox secret;
 static Process proc;
 static DateTime start;
 static volatile bool ready;
 static IntPtr job;
 static string config;
 static bool running,loading;
 [ThreadStatic] static string label;
 static T Find<T>(string name) where T:class {return (T)win.FindName(name);}
 static void Require(bool ok,string msg){if(!ok)throw new FormatException(msg);}
 static string Parse(string value,System.Net.IPAddress ip=null,int port=MixedPort){
  return NetworkConfig(ParseOutbound(value),ip,port);
 }
 static Map ParseOutbound(string value){
  xstream=null;
  if(!value.StartsWith("vless://",StringComparison.OrdinalIgnoreCase)){
   var uri=new Uri(CanonicalLink(value));return OtherOutbound(uri);
  }
  Uri u;
  Require(value.Length<=16384 && value.StartsWith("vless://",StringComparison.OrdinalIgnoreCase),"Вставьте одну ссылку vless:// целиком.");
  Require(Uri.TryCreate(value,UriKind.Absolute,out u) && u.Port>0 && u.Host.Length>0 && !Regex.IsMatch(value,@"\s"),"Проверьте адрес и порт в ссылке VLESS.");
  Guid id;
  Require(Guid.TryParse(u.UserInfo,out id) && id!=Guid.Empty,"Не найден корректный UUID в ссылке.");
  var q=HttpUtility.ParseQueryString(u.Query);
  var type=(q["type"]??"tcp").ToLowerInvariant();
  var sec=(q["security"]??"none").ToLowerInvariant();
  Require(sec=="none"||sec=="tls"||sec=="reality","Этот режим защиты не поддерживается.");
  Require(string.IsNullOrEmpty(q["encryption"])||q["encryption"]=="none","Поддерживается VLESS с encryption=none.");
  Require(string.IsNullOrEmpty(q["headerType"])||q["headerType"]=="none","Маскировка заголовков TCP не поддерживается.");
  var host=u.DnsSafeHost;
  var outbound=new Map{{"type","vless"},{"tag","vpn"},{"server",host},{"server_port",u.Port},{"uuid",id.ToString()}};
  var flow=q["flow"];
  if(!string.IsNullOrEmpty(flow)){
   Require(flow=="xtls-rprx-vision","Поддерживается только flow xtls-rprx-vision.");
   outbound["flow"]=flow;
  }
  if(sec!="none"){
   var tls=new Map{{"enabled",true},{"server_name",string.IsNullOrEmpty(q["sni"])?host:q["sni"]}};
   var fp=q["fp"];
   if(sec=="reality"){
    Require(Regex.IsMatch(q["pbk"]??"","^[A-Za-z0-9_-]{43}=?$"),"Проверьте публичный ключ REALITY (pbk).");
    Require(Regex.IsMatch(q["sid"]??"","^([0-9a-fA-F]{2}){0,8}$"),"Некорректный short ID REALITY.");
    tls["reality"]=new {enabled=true,public_key=q["pbk"].TrimEnd('='),short_id=q["sid"]??""};
    if(string.IsNullOrEmpty(fp)||fp=="none")fp="chrome";
   }
   if(!string.IsNullOrEmpty(fp)&&fp!="none")tls["utls"]=new {enabled=true,fingerprint=fp};
   if(!string.IsNullOrEmpty(q["alpn"]))tls["alpn"]=q["alpn"].Split(',');
   outbound["tls"]=tls;
  }
  var path=q["path"]??"/";
  var h=q["host"]??"";
  if(type=="xhttp"||type=="splithttp")XProfile(u,q,sec,id.ToString());
  else if(type=="ws"){
   var ws=new Map{{"type","ws"},{"path",path}};
   if(h!="")ws["headers"]=new {Host=h};
   outbound["transport"]=ws;
  }else if(type=="grpc")outbound["transport"]=new {type="grpc",service_name=q["serviceName"]??""};
  else if(type=="httpupgrade")outbound["transport"]=new {type="httpupgrade",path=path,host=h};
  else if(type=="http"||type=="h2")outbound["transport"]=new {type="http",path=path,host=h.Split(',')};
  else Require(type=="tcp"||type=="raw","Этот транспорт не поддерживается. Доступны XHTTP, TCP, WS, gRPC, HTTP и HTTPUpgrade.");
  label=u.Authority+"   ·   "+type.ToUpperInvariant()+" / "+sec.ToUpperInvariant();
  return outbound;
 }
 static void Changed(){
  if(editing)return;
  xstream=null;config=null; toggle.IsEnabled=false; server.ToolTip=null;server.Text="Не выбран";endpoint.Text="Нет профиля";
  string key=secret.Password.Trim();
  try{
   bool subscription=key.StartsWith("https://",StringComparison.OrdinalIgnoreCase)||key.StartsWith("local://");

   if(key!=savedUrl&&savedUrl!=""){links.Clear();selected=-1;savedUrl="";ReplaceRows(null);}
   if(direct!=null&&direct!=key)ReplaceRows(null);
   if(subscription){
    if(selected<0){info.Text="Нажмите «Загрузить». Сервер подписки получит HWID для своего домена.";return;}
    key=links[selected];
   }
   if(key==""){info.Text="Вставьте ключ или HTTPS-подписку, чтобы начать.";return;}
   string data=Parse(key);
   if(!subscription&&direct!=key)ReplaceRows(key);

   if(!loading)RememberServer();
   Log("Профиль готов | "+(xstream!=null?"XHTTP":ProtocolLabel()));config=data; server.Text=all.Count>0?all[Math.Max(0,selected)].Name:"Сервер";server.ToolTip=server.Text; toggle.IsEnabled=true;endpoint.Text="";
   info.Text=label.EndsWith("/ NONE")?"Внимание! В ссылке не включены TLS или REALITY.":"";
  }catch(FormatException e){info.Text=e.Message;}
  catch(Exception ex){Failure("Сохранение профиля",ex);info.Text="Не удалось прочитать или сохранить профиль.";}
  finally{Details();Find<TextBlock>("ModeLabel").Text=ProtocolLabel()+"   /   "+NetworkLabel();}
 }
 [DllImport("kernel32.dll")]static extern IntPtr CreateJobObject(IntPtr a,string b);
 [DllImport("kernel32.dll")]static extern bool SetInformationJobObject(IntPtr a,int b,IntPtr c,int d);
 [DllImport("kernel32.dll")]static extern bool AssignProcessToJobObject(IntPtr a,IntPtr b);
 [DllImport("kernel32.dll")]static extern bool CloseHandle(IntPtr h);
 static void ProtectChild(Process child){
  if(job!=IntPtr.Zero){if(!AssignProcessToJobObject(job,child.Handle))throw new Exception();return;}
  job=CreateJobObject(IntPtr.Zero,null);
  var p=Marshal.AllocHGlobal(144);
  try{
   Marshal.Copy(new byte[144],0,p,144);
   Marshal.WriteInt32(p,16,0x2000);
   if(!SetInformationJobObject(job,9,p,144)||!AssignProcessToJobObject(job,child.Handle))throw new Exception();
  }finally{Marshal.FreeHGlobal(p);}
 }
 static Process Launch(string command,string data,bool x=false){
  Log((x?"Xray":"sing-box")+" | "+command);string binary=x?Path.Combine(Path.GetDirectoryName(core),"xray.exe"):core;
  string hash=x?"1CA7A2CF61BA2C5D20B21A80D405B57933939751081CB289F07BD8DDF7CC3185":"3B05BED4DCBFCAF2CEA3DE786486D8BCC0354582B104A31DB67C3A7C27FF9B2C";
  using(var sha=SHA256.Create())
  using(var f=File.OpenRead(binary))
   Require(BitConverter.ToString(sha.ComputeHash(f)).Replace("-","")==hash,"Проверка ядра не пройдена.");
  var pi=new ProcessStartInfo(binary,x?"run "+(command=="check"?"-test ":"")+"-config stdin:":command+" -c stdin --disable-color"){
   WorkingDirectory=Path.GetDirectoryName(core),UseShellExecute=false,CreateNoWindow=true,RedirectStandardInput=true,RedirectStandardOutput=true,RedirectStandardError=true};
  var p=new Process{StartInfo=pi};
  DataReceivedEventHandler read=(s,e)=>{CoreMessage(e.Data,x);if(e.Data!=null && e.Data.Contains("sing-box started") && proc==p){ready=true;Log(Net.Tun?"Туннель запущен":"Локальный прокси запущен");}};
  p.ErrorDataReceived+=read;p.OutputDataReceived+=read;
  p.Start();
  if(command=="run"){if(x)xp=p;else proc=p;ProtectChild(p);}
  p.BeginErrorReadLine();p.BeginOutputReadLine();
  byte[] bytes=Encoding.UTF8.GetBytes(data);
  p.StandardInput.BaseStream.Write(bytes,0,bytes.Length);
  p.StandardInput.Close();
  return p;
 }
 static Brush inactiveOrb;
 static void IndicateConnection(bool active){
  var orb=Find<System.Windows.Shapes.Ellipse>("Orb");
  if(inactiveOrb==null)inactiveOrb=orb.Fill;
  orb.Fill=active?(Brush)win.FindResource("Accent"):inactiveOrb;
  Find<System.Windows.Shapes.Path>("Power").Stroke=new SolidColorBrush(active?Colors.MidnightBlue:Colors.White);
 }
 static void ReleaseCores(){
  Log("Остановка VPN");StopBridges();
  if(proc!=null){
   try{if(!proc.HasExited)proc.Kill();proc.WaitForExit(2500);}catch{}
   proc.Dispose();proc=null;
  }
  if(xp!=null){try{if(!xp.HasExited)xp.Kill();xp.WaitForExit(2000);}catch{} xp.Dispose();xp=null;}
  if(job!=IntPtr.Zero){CloseHandle(job);job=IntPtr.Zero;}
  ready=false;
 }
 static void Stop(string msg){
  ReleaseCores();
  ResetWindow(msg);
 }
 static void ResetWindow(string msg){
  running=false;
  Find<StackPanel>("Panel").IsEnabled=true;
  ShowPowerRunner(false);state.Text="Отключено";endpoint.Text="";info.Text=msg;toggle.Content="Подключить";
  IndicateConnection(false);
 }
 [STAThread] static int Main(string[] args){
  AppDomain.CurrentDomain.AssemblyResolve+=EmbeddedYaml;
  System.Net.ServicePointManager.SecurityProtocol=System.Net.SecurityProtocolType.Tls12;
  if(args.Length>0&&(args[0]=="--tunnel"||args[0]=="--tunnel-test"))return TunnelMain(args);
  if(args.Length>0&&args[0]=="--apply-update")return UpdateWorker.Run(args);
  bool test=args.Contains("--test");
  if(!test&&ElevateStartup(args.Contains("--startup")))return 0;
  if(test)journal=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"test-log.txt");
#if PORTABLE
  if(!test){
   try{
    Directory.CreateDirectory(dataFolder);
    var probePath=Path.Combine(dataFolder,Guid.NewGuid().ToString("N")+".tmp");
    using(var probeFile=new FileStream(probePath,FileMode.CreateNew,FileAccess.Write,FileShare.None,1,FileOptions.DeleteOnClose)){}
   }catch(Exception){
    MessageBox.Show("Распакуйте Gudini Portable в папку, доступную для записи. Не удалось открыть папку Data.","Gudini 1.8.3");
    return 1;
   }
  }
#endif
  Log("Запуск Gudini 1.8.3 · "+Edition);
  try{
   using(var stream=typeof(Gudini).Assembly.GetManifestResourceStream("Main.xaml"))win=(Window)XamlReader.Load(stream);
   var fonts=new Uri(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"core","fonts")+Path.DirectorySeparatorChar);
   var face=Directory.Exists(fonts.LocalPath)?Fonts.GetFontFamilies(fonts).FirstOrDefault(f=>f.Source.Contains("Manrope")):null;
   if(face==null)face=new FontFamily("Segoe UI");
   GlyphTypeface verifiedFont;
   if(test)Require(face.GetTypefaces().Any(t=>t.TryGetGlyphTypeface(out verifiedFont)&&verifiedFont.FontUri.ToString().ToLowerInvariant().Contains("manrope")),"Manrope font");
   win.FontFamily=face;
   win.SourceInitialized+=(s,e)=>ApplyFrame();
   state=Find<TextBlock>("State"); endpoint=Find<TextBlock>("Endpoint"); info=Find<TextBlock>("Info");server=Find<TextBlock>("Server");
   toggle=Find<Button>("Toggle");paste=Find<Button>("Paste");secret=new PasswordBox();
   refresh=Find<Button>("Refresh");LoadFlags();InitMenu();
   InitServers(test);InitPreferences();
   Find<Button>("Journal").Click+=(s,e)=>ShowJournal();
   secret.PasswordChanged+=(s,e)=>Changed();
   toggle.Click+=(s,e)=>Connect();
   InitTray();
   var clock=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(500)};
   clock.Tick+=(s,e)=>{Tick();UpdateTray();};clock.Start();
   Changed();
   if(test){
    Require(typeof(Gudini).Assembly.GetName().Version==new Version(1,8,3,0),"version");
    Require(new[]{file,settingsFile,collectionFile,TrafficPath()}.All(path=>Path.GetDirectoryName(path)==dataFolder),"data paths");
    StartBehavior(new Application(),true);
    Require(!win.IsVisible&&tray.Visible,"startup in tray");
    loading=true;
    ShowMenu(true);
    win.Show();win.UpdateLayout();
    Require(!toggle.IsEnabled&&Find<Grid>("Manage").IsVisible&&Find<PasswordBox>("Draft").IsVisible,"first launch");
    TestNodeImports();
    IndicateConnection(true);IndicateConnection(false);
    draft.Password="vless://11111111-2222-4444-8888-555555555555@example.org:443?type=xhttp&security=tls";
    ApplyDraft();
    Require(config!=null&&Find<Grid>("Manage").Visibility==Visibility.Collapsed&&!json.Serialize(xstream).Contains("x-hwid"),"profile save");
    ShowMenu(true);draft.Password="bad";ApplyDraft();Require(config!=null,"keep previous");ShowMenu(false);
    string testTitle="🇩🇪 Berlin";
    Require(Country(ref testTitle)=="DE"&&testTitle=="Berlin"&&images.Count>=240,"flag");
    Sample();win.UpdateLayout();
    Require(endpoint.Text=="","no idle subtitle");
    TestSnowfall();
    ShowPowerRunner(true);
    var runnerRotation=(RotateTransform)Find<Canvas>("PowerRunner").RenderTransform;
    if(SystemParameters.ClientAreaAnimation)WaitUi(()=>runnerRotation.Angle>25);
    win.UpdateLayout();RenderExample("runner.png");
    ShowPowerRunner(false);
    Require(!runnerRotation.HasAnimatedProperties&&runnerRotation.Angle==0,"runner reset");
    IndicateConnection(true);state.Text="Подключено";endpoint.Text="00:04:18";toggle.Content="Отключить";info.Text="Демонстрационные данные";win.UpdateLayout();
    var shot=new System.Windows.Media.Imaging.RenderTargetBitmap((int)win.ActualWidth,(int)win.ActualHeight,96,96,PixelFormats.Pbgra32);
    shot.Render(win);
    var encoder=new System.Windows.Media.Imaging.PngBitmapEncoder();
    encoder.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(shot));
    using(var fs=File.Create("connected.png"))encoder.Save(fs);
    IndicateConnection(false);state.Text="Отключено";endpoint.Text="";toggle.Content="Подключить";info.Text="";win.UpdateLayout();
    var bmp=new System.Windows.Media.Imaging.RenderTargetBitmap((int)win.ActualWidth,(int)win.ActualHeight,96,96,PixelFormats.Pbgra32);
    bmp.Render(win);
    var png=new System.Windows.Media.Imaging.PngBitmapEncoder();
    png.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(bmp));
    using(var fs=File.Create("preview.png"))png.Save(fs);
    Metadata("base64:U25vdyBWUE4=","upload=0; expire="+(long)(DateTime.UtcNow.AddDays(11)-new DateTime(1970,1,1)).TotalSeconds);
    Require(receivedTitle=="Snow VPN"&&receivedExpiry>0,"metadata");
    Put(new Profile{input=savedUrl,list=links.ToList(),title=receivedTitle,index=1,expires=receivedExpiry},-1,true);
    Require(library.items.Count==2&&library.active==1&&selected==1,"add profile");
    ShowMenu(true);Edit(0);Find<TextBox>("Nickname").Text="Домашний сервер";ApplyDraft();
    Require(library.active==1&&library.items[0].alias=="Домашний сервер","rename");
    string samplePath=Path.Combine(Path.GetTempPath(),Guid.NewGuid().ToString("N")+".bin");
    try{
     WriteLibrary(new Library(),samplePath);
     WriteLibrary(library,samplePath);
     library=DeserializeProfiles(Encoding.UTF8.GetString(ProtectedData.Unprotect(File.ReadAllBytes(samplePath),null,DataProtectionScope.CurrentUser)));
     Require(library.items.Count==2&&library.active==1&&library.items[1].Status().Contains("11 дн."),"encrypted profiles");
    }finally{File.Delete(samplePath);}
    SelectProfile(0);Require(direct!=null&&all.Count==1&&!Find<Button>("Reload").IsEnabled,"direct switch");
    SelectProfile(1);Require(selected==1&&all.Count==7,"subscription switch");
    Require(DeserializeProfiles(json.Serialize(new {input=savedUrl,list=links,index=1,hwid=false})).items[0].list.Count==7,"legacy profile");
    for(int j=0;j<all.Count;j++)all[j].Set(new[]{42,68,85,54,104,181,231}[j]);Details();
    ShowMenu(true);win.UpdateLayout();
    var menuBmp=new System.Windows.Media.Imaging.RenderTargetBitmap((int)win.ActualWidth,(int)win.ActualHeight,96,96,PixelFormats.Pbgra32);
    menuBmp.Render(win);var menuPng=new System.Windows.Media.Imaging.PngBitmapEncoder();
    menuPng.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(menuBmp));
    using(var fs=File.Create("subscriptions.png"))menuPng.Save(fs);
    ShowMenu(false);
    Require(Find<Button>("Reload").IsEnabled,"subscription refresh enabled");
    string chosen=links[selected];search.Text="Германия";
    var changedList=links.AsEnumerable().Reverse().ToList();
    string rotated=chosen.Replace("11111111-","99999999-");
    Require(PreferredServer(new List<string>{links[0],rotated},chosen)==1,"rotated subscription credentials");
    Require(PreferredServer(new List<string>{"vless://invalid",chosen},null)==1,"skip invalid default server");
    bool invalidRejected=false;
    try{PreferredServer(new List<string>{"vless://bad"},chosen);}catch(FormatException){invalidRejected=true;}
    Require(invalidRejected&&links[selected]==chosen,"reject unusable subscription");
    Require(MatchServer(new List<string>{rotated,chosen.Replace("11111111-","88888888-")},chosen)==-1,"ambiguous replacement");
    var beforeRefresh=all.ToDictionary(n=>links[n.Index],n=>n.Delay);
    var updatedProfile=new Profile{input=savedUrl,list=changedList,index=changedList.IndexOf(chosen),expires=receivedExpiry+86400};
    var changedKeys=changedList.ToList();changedKeys[0]=rotated;
    minute.Start();
    ApplyRefresh(new Profile{input=savedUrl,list=changedKeys,index=updatedProfile.index},library.active,true);
    Require(minute.IsEnabled&&!refreshing&&all[0].PingText=="—"&&all[selected].Delay==68,"refresh keeps timer and skips changed keys");
    minute.Stop();
    ApplyRefresh(updatedProfile,library.active);
    Require(!minute.IsEnabled&&!refreshing&&all.Skip(1).All(n=>n.Delay==beforeRefresh[links[n.Index]]),"refresh preserves latency by profile");
    int refreshStamp=revision;
    ApplyRefresh(updatedProfile,library.active,true);
    Require(revision==refreshStamp,"metadata refresh leaves measurements intact");
    Require(links[selected]==chosen&&search.Text=="Германия"&&library.items[library.active].expires==receivedExpiry+86400,"refresh selection");
    var notice=Find<Border>("RefreshNotice");
    WaitUi(()=>notice.IsVisible&&notice.Opacity>.95);
    Require(!notice.IsHitTestVisible&&info.Text==String.Empty,"refresh toast without footer");
    RenderExample("subscription-updated.png");
    WaitUi(()=>!notice.IsVisible);
    TestCards();TestPreferences();testPing=()=>73;
    try{TestSession();TestTimer();}finally{testPing=null;}
    foreach(var q in new[]{"type=tcp&security=reality&flow=xtls-rprx-vision&sni=example.org&pbk=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA&sid=1234","security=tls&type=ws&path=%2Fa&host=example.org","type=grpc&security=tls&serviceName=test","type=httpupgrade&security=tls","type=tcp","type=h2&security=tls&host=example.org"}){
     secret.Password="vless://11111111-2222-4444-8888-555555555555@example.org:443?"+q+"#Test";
     Require(config!=null,info.Text);
     File.WriteAllText("test.json",config);
     using(var p=Launch("check",config)){p.WaitForExit();Require(p.ExitCode==0,"check "+q);}
    }
    var uri=new Uri("https://example.org/sub");
    Require(Request(uri).Headers["x-hwid"]==Hwid("example.org")&&Hwid("example.org")!=Hwid("example.net"),"hwid");
    string prefix="vless://11111111-2222-4444-8888-555555555555@example.org:443?type=xhttp&path=%2Fa&host=example.org&";
    var list=Decode(Convert.ToBase64String(Encoding.UTF8.GetBytes(prefix+"security=tls\n"+prefix+"security=tls&mode=auto")));
    Require(list.Count==2,"list");
    Require(new Profile{list=list}.Status()=="Серверов 2","no expiry");
    secret.Password=uri.AbsoluteUri;savedUrl=secret.Password;links=list;
    Find<StackPanel>("Panel").IsEnabled=false;
    Populate(1);
    Find<StackPanel>("Panel").IsEnabled=true;
    Require(config!=null&&selected==1,"subscription");
    CheckSubscriptionErrors();
    Failure("Подписка",new System.Net.WebException(prefix,System.Net.WebExceptionStatus.ReceiveFailure));
    CoreMessage("error "+prefix,true);
    var audit=File.ReadAllText(journal);
    Require(audit.Contains("ReceiveFailure")&&!audit.Contains("vless://")&&!audit.Contains("example.org")&&!audit.Contains(Hwid("example.org"))&&!audit.Contains("11111111-2222"),"log privacy");
    foreach(var suffix in new[]{"mode=auto&security=tls&extra=%7B%22noGRPCHeader%22%3Atrue%7D","mode=stream-up&security=reality&sni=example.org&pbk=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA&sid=1234","mode=packet-up&security=tls","mode=stream-one&security=tls"}){
     secret.Password=prefix+suffix+"&hwid=1";Require(json.Serialize(xstream).Contains("x-hwid"),"automatic hwid");
     Require(config!=null&&xstream!=null,info.Text);
     string data=config;
     StartX(ref data,System.Net.IPAddress.Parse("192.0.2.1"));
     using(var p=Launch("check",data)){p.WaitForExit();Require(p.ExitCode==0,"sb xhttp");}
     Stop("");
    }
    secret.Password="bad";Require(config==null,"invalid accepted");
    File.Delete("test.json");
    Launch("run","{}");
    for(int i=0;i<50 && !ready && !proc.HasExited;i++)System.Threading.Thread.Sleep(100);
    bool started=ready;
    Stop("");
    Require(started,"Core launch failed");
    busy=true;UpdateTray();Require(!trayRestart.Enabled,"restart during download");busy=false;
    secret.Password="vless://11111111-2222-4444-8888-555555555555@127.0.0.1:443?security=tls";
    Connect();WaitUi(()=>running&&state.Text=="Подключено");
    Require(Find<Canvas>("PowerRunner").Visibility==Visibility.Collapsed&&!Find<Canvas>("PowerRunner").RenderTransform.HasAnimatedProperties,"runner stopped");
    var oldSession=session;
    win.Close();UpdateTray();
    Require(!win.IsVisible&&trayRestart.Enabled&&trayRestart.Text=="Перезапустить","tray restart available");
    trayRestart.PerformClick();
    Require(tray==null&&closing&&restartRequested&&!running&&restartSession==oldSession,"tray restart exit");
    Require(FinishRestart()&&oldSession.task.IsCompleted,"restart worker cleanup");
    return 0;
   }
   try{
    loading=true;
    Restore();
   }catch(Exception e){Failure("Загрузка профиля",e);info.Text="Не удалось загрузить ключ. Вставьте его заново.";}finally{loading=editing=false;}
   if(secret.Password.Length==0)ShowMenu(true);

   var app=new Application();
   app.SessionEnding+=(s,e)=>exitRequested=true;
   app.Exit+=(s,e)=>DisposeTray();
   StartBehavior(app,args.Contains("--startup"));
   InitializeUpdates(args);
   app.Run();return FinishRestart()?0:1;
  }catch(Exception e){
   Failure("Приложение",e);if(test)File.WriteAllText("test-error.txt",e.ToString());
   else MessageBox.Show("Не удалось открыть приложение.","Gudini");
   return 1;
  }
 }
}






