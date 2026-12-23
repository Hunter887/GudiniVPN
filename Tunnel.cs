using System;
using System.IO;
using System.IO.Pipes;
using System.Diagnostics;
using System.Linq;
using System.Net;
using System.Security.Principal;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Controls;
using Microsoft.Win32.SafeHandles;

partial class Gudini {
 [DllImport("kernel32.dll",SetLastError=true)]
 static extern bool GetNamedPipeClientProcessId(SafePipeHandle pipe,out uint id);
 [DllImport("kernel32.dll",SetLastError=true)]
 static extern bool GetNamedPipeServerProcessId(SafePipeHandle pipe,out uint id);

 static bool IsAdmin(){
  return new WindowsPrincipal(WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator);
 }
 static bool CoreStopped(){
  return proc==null||proc.HasExited||(xp!=null&&xp.HasExited);
 }
 static void RunCores(string active,Task stop,IPAddress ip){
  if(xstream!=null||Net.Tun&&extraRoutes.Values.Any(x=>x.Stream!=null)){
   if(stop.IsCompleted)return;
   StartX(ref active,ip);
  }
  if(stop.IsCompleted)return;
  using(var check=Launch("check",active)){
   if(!check.WaitForExit(5000)){check.Kill();throw new TimeoutException();}
   Require(check.ExitCode==0,"Ядро отклонило параметры VLESS.");
  }
  if(stop.IsCompleted)return;
  ready=false;
  Launch("run",active);
 }
 // This runs only inside the isolated worker, before Windows routes change.
 static bool Preflight(string key,IPAddress ip,Task stop){
  bool tun=Net.Tun,lan=Net.Lan;
  try{
   Net.Tun=false;Net.Lan=false;
   Log("Проверка HTTPS до TUN");
   RunCores(Parse(key,ip),stop,ip);
   var limit=Stopwatch.StartNew();
   while(!stop.IsCompleted&&!ready&&!CoreStopped()&&limit.ElapsedMilliseconds<4000)Thread.Sleep(40);
   if(stop.IsCompleted||!ready||CoreStopped())return false;
   var result=Task.Run(()=>CheckPath(false));
   while(!stop.IsCompleted&&!CoreStopped()&&!result.IsCompleted)Thread.Sleep(40);
   return !stop.IsCompleted&&!CoreStopped()&&result.Result;
  }finally{
   Net.Tun=tun;Net.Lan=lan;
   ReleaseCores();
  }
 }
 // The worker has no WPF window. Losing the UI pipe ends its only session.
 static int TunnelMain(string[] args){
  Guid token;int parent;
  bool demo=args[0]=="--tunnel-test";
  if(args.Length!=3||!Guid.TryParseExact(args[1],"N",out token)||!Int32.TryParse(args[2],out parent))return 2;
  if(demo)journal=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"test-log.txt");
  using(var pipe=new NamedPipeClientStream(".","Gudini-"+token.ToString("N"),PipeDirection.InOut,PipeOptions.Asynchronous,TokenImpersonationLevel.Identification)){
   try{
    pipe.Connect(5000);
    uint id;
    if(!GetNamedPipeServerProcessId(pipe.SafePipeHandle,out id)||id!=parent)return 3;
    using(var owner=Process.GetProcessById(parent))
     if(!String.Equals(owner.MainModule.FileName,Process.GetCurrentProcess().MainModule.FileName,StringComparison.OrdinalIgnoreCase))return 3;
    var reader=new BinaryReader(pipe,Encoding.UTF8,true);
    int size=reader.ReadInt32();
    if(size<1||size>65536)return 4;
    byte[] bytes=reader.ReadBytes(size);
    if(bytes.Length!=size)return 4;
    legacyHwid=reader.ReadBoolean();
    int flags=reader.ReadByte();
    bool automatic=(flags&128)!=0;
    prefs.Network=new NetworkOptions{Tun=(flags&1)!=0,Proxy=(flags&2)!=0,Ai=(flags&4)!=0,Ru=(flags&8)!=0,
     Retry=(flags&16)!=0,Kill=(flags&32)!=0,Lan=(flags&64)!=0,Resolver=reader.ReadByte()};
    int ruleSize=reader.ReadInt32();
    if(ruleSize<2||ruleSize>1048576)return 4;
    var ruleBytes=reader.ReadBytes(ruleSize);
    if(ruleBytes.Length!=ruleSize)return 4;
    var payload=json.Deserialize<RulePayload>(Encoding.UTF8.GetString(ruleBytes));
    var profile=payload.profile;
    ValidateRoute(profile);
    prefs.Routing=new RouteBook{defaults=profile};
    var meter=new Meter(reader.ReadInt32(),reader.ReadString());
    Net.Normalize();
    if(automatic){
     Net.Lan=false;
     if(Net.Proxy&&(Net.Kill||profile.custom||ProxyProtected())){pipe.WriteByte(17);return 5;}
    }
    if(!demo&&Net.Tun&&!IsAdmin())return 2;
    string key=Encoding.UTF8.GetString(bytes);
    Array.Clear(bytes,0,bytes.Length);
    var stop=pipe.ReadAsync(new byte[1],0,1);
    var uri=new Uri(key);
    if(!demo&&Net.Tun&&profile.custom){
     try{PrepareRoutes(payload,key);}catch(Exception e){Failure("Загрузка правил",e);pipe.WriteByte(18);return 5;}
    }
    IPAddress[] candidates;
    try{candidates=demo?new[]{IPAddress.Loopback}:ServerIps(uri.DnsSafeHost);}
    catch(Exception e){Failure("DNS сервера VPN",e);pipe.WriteByte(7);return 5;}
    if(stop.IsCompleted)return 0;
    if(!demo){
     var local=new System.Net.Sockets.TcpListener(IPAddress.Loopback,MixedPort);
     try{local.ExclusiveAddressUse=true;local.Start();}
     catch(System.Net.Sockets.SocketException e){Failure("Порт прокси",e);pipe.WriteByte(8);return 5;}
     finally{local.Stop();}
    }
    int addressIndex=0;
    IPAddress ip=candidates[0];
    NetworkGuard guard=null;
    try{if(!demo&&Net.Kill)guard=new NetworkGuard(ip,uri.Port);}
    catch(Exception e){Failure("Kill Switch",e);pipe.WriteByte(9);return 5;}
    using(guard){
     if(!demo&&Net.Tun){
      pipe.WriteByte(10);
      while(!Preflight(key,ip,stop)){
       if(stop.IsCompleted)return 0;
       if(guard!=null||addressIndex+1>=Math.Min(2,candidates.Length)){
        Log("Нет ответа через сервер до запуска TUN");
        pipe.WriteByte(13);return 5;
       }
       ip=candidates[++addressIndex];
      }
      if(stop.IsCompleted)return 0;
      Log("Проверка до TUN успешна");
     }
     ProxyScope proxy=null;
     bool connected=false,simulateDrop=demo&&Net.Retry;
     int failures=0,attempt=0;
     try{
      while(!stop.IsCompleted){
       try{
        physicalAdapter=!demo&&Net.Tun?OutgoingAdapter(ip):null;
        if(!demo&&Net.Tun)Log(remoteFallback!=0?"Резервный маршрут сервера до TUN":physicalAdapter!=null?"Маршрут сервера выбран до TUN":"Автовыбор маршрута сервера");
        if(demo||Net.Tun){
         var route=new BinaryWriter(pipe,Encoding.UTF8,true);
         route.Write((byte)14);route.Write(ip.ToString());route.Write(physicalAdapter??"");route.Flush();
        }
        string active=Parse(key,ip);
        if(demo){active="{}";xstream=null;}
        else Log("Транспорт | "+label.Split('·').Last().Trim()+" | "+Net.Mode()+" | DNS "+resolverNames[remoteFallback==0?ResolverOrder()[0]:remoteFallback]);
        RunCores(meter.Configure(active),stop,ip);
        var deadline=DateTime.UtcNow.AddSeconds(15);
        while(!stop.IsCompleted&&!ready&&!CoreStopped()&&DateTime.UtcNow<deadline)Thread.Sleep(60);
        if(stop.IsCompleted)break;
        if(!ready||CoreStopped())throw new InvalidOperationException();
        if(!demo){
         pipe.WriteByte(10);
         Log("Проверка соединения | "+Net.Mode()+" | попытка "+(attempt+1));
         var test=Task.Run(()=>VerifyLink(Net.Tun,CheckPath));
         while(!test.IsCompleted&&!stop.IsCompleted&&!CoreStopped())Thread.Sleep(75);
         if(stop.IsCompleted)break;
         if(CoreStopped())throw new InvalidOperationException();
         int outcome=test.Result;
         if(outcome!=1){
          Log(outcome==12?"Прокси отвечает, трафик TUN не проходит":"Нет ответа через VPN от обоих проверочных сайтов");
          if(attempt<1){
           if(Net.Tun&&remoteFallback==0){
            remoteFallback=ResolverOrder()[0]==1||ResolverOrder()[0]==4?2:1;
            Log("Повтор TUN | отдельный маршрут до проверенного IP | system | MTU 1280 | DNS "+resolverNames[remoteFallback]);
           }else if(guard==null&&candidates.Length>1){
            addressIndex=(addressIndex+1)%candidates.Length;
            ip=candidates[addressIndex];
            Log("Повтор с другим IP того же сервера");
           }else if(!Net.Retry){
            if(!connected){pipe.WriteByte((byte)outcome);return 5;}
            throw new IOException();
           }
           attempt++;ReleaseCores();Thread.Sleep(400);continue;
          }
          if(!connected&&automatic&&Net.Tun&&!Net.Kill&&!profile.custom&&guard==null&&!ProxyProtected()){
           // Preflight succeeded and both TUN attempts failed. Recheck before editing Windows settings.
           ReleaseCores();remoteFallback=0;physicalAdapter=null;attempt=0;
           Net.Tun=false;Net.Proxy=true;Net.Lan=false;
           pipe.WriteByte(16);
           Log("Авто · TUN недоступен, проверяем системный прокси");
           continue;
          }
          if(!connected){pipe.WriteByte((byte)(Net.Tun&&outcome==11?15:outcome));return 5;}
          throw new IOException();
         }
         Log("Доступ через VPN проверен");
        }
        attempt=0;
        if(!demo&&Net.Proxy&&proxy==null){
         if(automatic&&ProxyProtected()){pipe.WriteByte(17);return 5;}
         proxy=new ProxyScope(Microsoft.Win32.Registry.CurrentUser.OpenSubKey(InternetSettings,true),automatic);
        }
        pipe.WriteByte(1);connected=true;failures=0;
        if(simulateDrop){
         simulateDrop=false;
         Thread.Sleep(1000);
         throw new IOException("Test connection drop");
        }
        var next=DateTime.UtcNow.AddSeconds(30);
        Task<bool> probe=null;
        int missed=0;
        while(!stop.IsCompleted){
         if(CoreStopped())throw new InvalidOperationException();
         if(!demo&&Net.Retry&&probe==null&&DateTime.UtcNow>=next)probe=Task.Run(()=>CheckLink());
         if(probe!=null&&probe.IsCompleted){
          missed=probe.Result?0:missed+1;probe=null;next=DateTime.UtcNow.AddSeconds(30);
          if(missed>=2)throw new TimeoutException();
         }
         Thread.Sleep(100);
        }
       }catch(Exception e){
        if(stop.IsCompleted)break;
        if(!connected||(!Net.Retry&&guard==null))throw;
        Failure("Разрыв VPN",e);
        pipe.WriteByte(Net.Retry?(byte)5:(byte)6);
        ReleaseCores();
        if(!Net.Retry){while(!stop.IsCompleted)Thread.Sleep(150);break;}
        int delay=Math.Min(30,2<<Math.Min(4,failures++));
        for(int i=0;i<delay*10&&!stop.IsCompleted;i++)Thread.Sleep(100);
       }
      }
     }finally{
      try{if(proxy!=null)proxy.Dispose();}finally{ReleaseCores();}
     }
    }
    return 0;
   }catch(Exception e){
    Failure("Фоновый запуск VPN",e);
    try{if(pipe.IsConnected)pipe.WriteByte((byte)(e is FormatException?2:3));}catch{}
    return 5;
   }finally{ReleaseCores();}
  }
 }
 sealed class Session : IDisposable {
  readonly string token=Guid.NewGuid().ToString("N");
  readonly NamedPipeServerStream pipe;
  readonly bool demo;
  volatile byte flags;
  readonly byte resolver;
  readonly bool auto,custom;
  public volatile NetworkPlan plan;
  readonly byte[] ruleData;
  volatile bool cancelled;
  public volatile int status;
  public volatile PingRoute pingRoute;
  public bool UsesTun {get{return !demo&&(flags&1)!=0;}}
  public bool cleanupFailed;
  public readonly Meter meter=Meter.Create();
  public volatile int generation;
  public Task task;
  public Session(bool test){
   demo=test;auto=Net.AutoNetwork&&!demo;custom=ActiveRoute.custom;
   flags=(byte)((Net.Tun?1:0)|(Net.Proxy?2:0)|(Net.Ai?4:0)|(Net.Ru?8:0)|(Net.Retry?16:0)|(Net.Kill?32:0)|(Net.Lan?64:0));
   resolver=(byte)Net.Resolver;
   ruleData=Encoding.UTF8.GetBytes(json.Serialize(RoutePayload(test)));
   pipe=new NamedPipeServerStream("Gudini-"+token,PipeDirection.InOut,1,PipeTransmissionMode.Byte,PipeOptions.Asynchronous);
  }
  public void Begin(string key,bool hwid){
   task=Task.Run(()=>Run(key,hwid));
  }
  void Run(string key,bool hwid){
   Process worker=null;
   try{
    if(auto){
     plan=InspectNetwork((flags&32)!=0,custom);
     flags=AutomaticFlags(flags,plan);
     Log("Авто · "+plan.Summary);
    }
    var self=Process.GetCurrentProcess();
    var psi=new ProcessStartInfo(self.MainModule.FileName,(demo?"--tunnel-test ":"--tunnel ")+token+" "+self.Id){
     UseShellExecute=true,WindowStyle=ProcessWindowStyle.Hidden,WorkingDirectory=AppDomain.CurrentDomain.BaseDirectory
    };
    if(!demo&&(flags&1)!=0&&!IsAdmin()){Log("Запрос прав для фонового процесса");psi.Verb="runas";}
    if(cancelled)return;
    worker=Process.Start(psi);
    if(cancelled)return;
    var wait=pipe.BeginWaitForConnection(null,null);
    if(!wait.AsyncWaitHandle.WaitOne(10000))throw new TimeoutException();
    pipe.EndWaitForConnection(wait);
    uint id;
    if(!GetNamedPipeClientProcessId(pipe.SafePipeHandle,out id)||id!=worker.Id)throw new InvalidOperationException();
    byte[] bytes=Encoding.UTF8.GetBytes(key);
    var writer=new BinaryWriter(pipe,Encoding.UTF8,true);
    writer.Write(bytes.Length);writer.Write(bytes);writer.Write(hwid);writer.Write(flags);writer.Write(resolver);writer.Write(ruleData.Length);writer.Write(ruleData);writer.Write(meter.port);writer.Write(meter.secret);writer.Flush();
    Array.Clear(bytes,0,bytes.Length);
    var signal=new byte[1];
    while(!cancelled){
     int n=pipe.ReadAsync(signal,0,1).GetAwaiter().GetResult();
     if(n==0){status=3;break;}
     if(signal[0]==16&&auto&&plan!=null&&plan.allowFallback){
      flags=(byte)((flags&~1)|2);pingRoute=null;
      plan=new NetworkPlan{kind=plan.kind,useProxy=true,reason="TUN не прошёл проверку. Только приложения с поддержкой прокси Windows."};
      continue;
     }
     if(signal[0]==14){
      var reader=new BinaryReader(pipe,Encoding.UTF8,true);
      pingRoute=new PingRoute(IPAddress.Parse(reader.ReadString()),reader.ReadString());
      continue;
     }
     if(signal[0]==1)generation++;
     status=signal[0];
     if(status!=1&&status!=5&&status!=6&&status!=10){
      Log("Подключение не выполнено | код "+status);break;
     }
    }
   }catch(Exception e){
    if(!cancelled){
     Failure("Фоновый процесс VPN",e);
     status=e is System.ComponentModel.Win32Exception&&((System.ComponentModel.Win32Exception)e).NativeErrorCode==1223?4:3;
    }
   }finally{
    pipe.Dispose();
    if(worker!=null){
     try{cleanupFailed=!worker.WaitForExit(15000);}catch{cleanupFailed=true;}
     worker.Dispose();
    }
   }
  }
  public void Dispose(){
   cancelled=true;
   pipe.Dispose();
  }
 }
 static Session session;
 static void WaitUi(Func<bool> done){
  var frame=new System.Windows.Threading.DispatcherFrame();
  var timer=new System.Windows.Threading.DispatcherTimer{Interval=TimeSpan.FromMilliseconds(50)};
  var until=DateTime.UtcNow.AddSeconds(12);
  timer.Tick+=(s,e)=>{if(done()||DateTime.UtcNow>until)frame.Continue=false;};
  timer.Start();System.Windows.Threading.Dispatcher.PushFrame(frame);timer.Stop();
  Require(done(),"tunnel lifecycle: "+state.Text+" "+info.Text);
 }
 static void TestSession(){
  var window=win;bool visible=win.IsVisible;var handle=new System.Windows.Interop.WindowInteropHelper(win).Handle;int index=selected;search.Text="Германия";
  prefs.AutoConnect=true;StartupActions();prefs.AutoConnect=false;
  WaitUi(()=>state.Text=="Подключено"||(!running&&!stopping));
  Require(running&&state.Text=="Подключено","worker not ready: "+info.Text);
  var current=session;
  Require(current.pingRoute!=null&&IPAddress.IsLoopback(current.pingRoute.Target),"worker ping target");
  WaitUi(()=>current.meter.sample!=null);
  var target=all[index];
  string originalHost=target.Host;
  target.Host="127.0.0.1";
  var other=all.First(n=>n!=target);
  int oldPing=other.Delay;
  Require(pingCurrent.IsEnabled,"ping button enabled");
  pingCurrent.RaiseEvent(new System.Windows.RoutedEventArgs(Button.ClickEvent));
  Require(!pingCurrent.IsEnabled&&probingNode==target,"ping started");
  WaitUi(()=>probingNode==null);
  Require(target.Delay>=0&&other.Delay==oldPing&&Find<TextBlock>("Latency").Text==target.PingText&&pingCurrent.IsEnabled,"single server ping");
  Require(noticeTimer.IsEnabled&&Find<TextBlock>("RefreshNoticeText").Text=="Пинг обновлён","single ping notice");
  WaitUi(()=>Find<Border>("RefreshNotice").Opacity>.95);
  RenderExample("ping-updated.png");
  target.Host=originalHost;
  string previous=links[other.Index];
  links[other.Index]="vless://bad";
  SelectServer(other.Index);
  Require(session==current&&running&&selected==index,"invalid server keeps session");
  links[other.Index]=previous;
  var updated=links.ToList();updated.Add(links[0]+"-new");
  ApplyRefresh(new Profile{input=savedUrl,list=updated,index=selected},library.active);
  Require(all.Count==updated.Count&&session==current&&running&&selected==index,"refresh while connected");
  win.Close();
  Require(!win.IsVisible&&tray.Visible&&running&&!closing&&session==current&&!current.task.IsCompleted,"tray hide");
  prefs.PauseHidden=true;
  MeasureCurrent();
  Require(probingNode==null,"hidden auto ping paused");
  prefs.PauseHidden=false;
  RestoreWindow();
  Require(win.IsVisible&&session==current&&running&&tray.Text.Contains("Подключено"),"tray restore");
  toggle.RaiseEvent(new System.Windows.RoutedEventArgs(Button.ClickEvent));
  WaitUi(()=>!stopping&&current.task.IsCompleted);
  Require(win==window&&win.IsVisible==visible&&handle!=IntPtr.Zero&&handle==new System.Windows.Interop.WindowInteropHelper(win).Handle,"window state"); Require(search.Text=="Германия"&&selected==index,"selection");Require(toggle.IsEnabled,"toggle state");
  var offline=all[index];string savedHost=offline.Host;
  offline.Host="127.0.0.1";offline.Set(-1);Details();
  Require(pingCurrent.IsEnabled,"offline ping available");
  pingCurrent.RaiseEvent(new System.Windows.RoutedEventArgs(Button.ClickEvent));
  WaitUi(()=>probingNode==null);
  Require(offline.Delay>=0&&pingCurrent.IsEnabled,"offline ping result");
  offline.Host=savedHost;
  Net.Retry=true;
  toggle.RaiseEvent(new System.Windows.RoutedEventArgs(Button.ClickEvent));
  WaitUi(()=>session!=null&&session.status==5);
  WaitUi(()=>session!=null&&session.status==1&&state.Text=="Подключено");
  Net.Retry=false;
  Require(running,"second connection");
  current=session;Connect();
  WaitUi(()=>!stopping&&current.task.IsCompleted);
  Require(toggle.IsEnabled&&selected==index,"reconnect");
  prefs.Hotkeys=true;
  Shortcut(toggleId);
  WaitUi(()=>running&&state.Text=="Подключено");
  var first=session;
  Shortcut(nextId);
  WaitUi(()=>!switchingServer&&running&&state.Text=="Подключено");
  Require(first!=session&&selected!=index,"switch while connected");
  Shortcut(toggleId);
  WaitUi(()=>!running&&!stopping);
  prefs.Hotkeys=false;
  selected=index;Changed();RenderRows();
  Connect();current=session;Connect();
  WaitUi(()=>!stopping&&current.task.IsCompleted);
  Require(toggle.IsEnabled&&!running&&win==window,"cancel");
  search.Clear();
  Connect();current=session;
  current.status=10;Tick();
  Require(state.Text=="Подключение…"&&endpoint.Text==""&&server.Text==all[index].Name,"connecting view");
  win.UpdateLayout();RenderExample("connecting.png");
  int lastChoice=(index+2)%all.Count;
  rows.SelectedItem=all[(index+1)%all.Count];
  rows.SelectedItem=all[lastChoice];
  WaitUi(()=>!switchingServer&&running&&state.Text=="Подключено");
  Require(current.task.IsCompleted&&session!=current&&selected==lastChoice,"latest selection during connect");
  current=session;
  var tile=Tile(all[index],false,0);
  ((Button)((DockPanel)tile.Child).Children[1]).RaiseEvent(new System.Windows.RoutedEventArgs(Button.ClickEvent));
  WaitUi(()=>!switchingServer&&running&&state.Text=="Подключено");
  Require(current.task.IsCompleted&&session!=current&&selected==index,"card switch while connected");
  Connect();
  rows.SelectedItem=all[lastChoice];
  WaitUi(()=>!stopping);
  Require(!running&&selected==lastChoice&&toggle.IsEnabled,"manual stop stays offline");
  rows.SelectedItem=all[index];
  Require(!running&&selected==index,"offline selection");
 }
 static bool closing,stopping,checkingLink;
 static void Connect(){
  if(stopping)return;
  if(running){Disconnect("VPN отключён.");return;}
  if(config==null||busy)return;
  try{
   string key=links.Count==0?secret.Password.Trim():links[selected];
   if(Net.Tun&&ActiveRoute.custom&&!testing){
    var missing=ActiveRoute.entries.FirstOrDefault(r=>Bound(r)&&!all.Any(n=>n.FavoriteId==r.server));
    if(missing!=null){info.Text="Сервер правила недоступен в текущей подписке. Проверьте раздел «Правила».";return;}
    if(Net.Kill&&ActiveRoute.entries.Any(r=>Bound(r)&&r.server!=FavoriteKey(new Uri(key)))){
     info.Text="Kill Switch разрешает только основной сервер. Измените сервер в правилах.";return;
    }
   }
   session=new Session(testing);preview=null;
   ResetMeasurements();
   running=true;checkingLink=false;start=DateTime.UtcNow;
   state.Text="Подключение…";toggle.Content="Отменить";endpoint.Text="";
   Find<StackPanel>("Panel").IsEnabled=false;
   RedrawOptions();
   info.Text=Net.AutoNetwork?"Определяем сеть Windows…":!Net.Tun?"Запуск локального прокси…":IsAdmin()?"Запускается сетевой интерфейс Windows…":"Подтвердите запуск VPN в окне Windows.";
   Log("Подключение VPN | "+NetworkLabel()+" | сервер № "+(Math.Max(0,selected)+1));
   session.Begin(key,legacyHwid);
  }catch(Exception e){Failure("Запуск VPN",e);Disconnect("Не удалось запустить VPN. Откройте журнал.");}
 }
 static void Disconnect(string message){
  if(stopping)return;
  stopping=true;running=false;UpdateReloadButton();
  SaveTraffic();
  var current=session;session=null;
  ResetMeasurements();Details();
  toggle.IsEnabled=false;state.Text="Отключение…";
  if(current!=null)current.Dispose();
  if(closing)return;
  var timer=new System.Windows.Threading.DispatcherTimer{Interval=TimeSpan.FromMilliseconds(80)};
  var deadline=DateTime.UtcNow.AddSeconds(4);
  timer.Tick+=(s,e)=>{
   if(current!=null&&current.task!=null&&!current.task.IsCompleted&&(switchingServer||DateTime.UtcNow<deadline))return;
   timer.Stop();
   if(closing)return;
   bool blocked=switchingServer&&current!=null&&current.cleanupFailed;
   if(blocked)switchingServer=false;
   ResetWindow(message);
   Find<TextBlock>("ModeLabel").Text="VLESS   /   "+NetworkLabel();
   stopping=false;if(Net.AutoNetwork&&Find<Grid>("Preferences").IsVisible)PreviewNetwork();RedrawOptions();
   if(!switchingServer&&prefs.AutoPing)Measure();
   if(deferredProfile){deferredProfile=false;string filter=search.Text;LoadActive();search.Text=filter;}
   Find<StackPanel>("Panel").IsEnabled=!busy;
   toggle.IsEnabled=config!=null&&!busy;
   UpdateReloadButton();FinishSelection();
   if(blocked)info.Text="Предыдущее подключение ещё завершается. Повторите подключение позже.";
  };
  timer.Start();
 }
 static void Tick(){
  if(!running||session==null)return;
  var age=DateTime.UtcNow-start;
  int status=session.status;
  if(status!=10)checkingLink=false;
  switch(status){
   case 0:
    if(age.TotalSeconds>45)Disconnect("Время ожидания подключения истекло.");
    break;
   case 1:
    PollMeter(session);
    if(state.Text!="Подключено"){
     IndicateConnection(true);start=DateTime.UtcNow;age=TimeSpan.Zero;
     state.Text="Подключено";toggle.Content="Отключить";
     if(session.UsesTun){ResetMeasurements();if(prefs.AutoPing)Measure();else MeasureCurrent();}
     Details();
     Find<TextBlock>("ModeLabel").Text="VLESS   /   "+NetworkLabel();
     RedrawOptions();
     info.Text=Net.AutoNetwork&&session.plan!=null&&session.plan.useProxy?"Системный прокси · только приложения с поддержкой прокси Windows · LAN выключен":NetworkLabel()+"   ·   "+ProxyAddress+(Net.Kill?"   ·   Kill Switch активен":"");
    }
    endpoint.Text=age.ToString(@"hh\:mm\:ss");
    break;
   case 5:case 6:
    if(state.Text=="Повторный запуск…"||state.Text=="Связь потеряна")break;
    state.Text=session.status==5?"Повторный запуск…":"Связь потеряна";
    endpoint.Text=Net.Kill?"Kill Switch активен":"Ожидание сети";
    info.Text=Net.Kill?"Прямой доступ заблокирован до отключения VPN.":"Восстанавливаем соединение.";
    IndicateConnection(false);Details();break;
   case 10:
    if(!checkingLink){
     checkingLink=true;state.Text="Подключение…";endpoint.Text="";info.Text="";
     IndicateConnection(false);toggle.Content="Отменить";Details();
     start=DateTime.UtcNow;
    }else if(age.TotalSeconds>50)Disconnect("Проверка VPN заняла слишком много времени. Попробуйте другой сервер.");
    break;
   case 18:Disconnect("Не удалось загрузить геоданные или подключить сервер правила. Проверьте «Правила».");break;
   case 17:Disconnect("Настройки прокси Windows изменились. Подключитесь заново для проверки сети.");break;
   case 13:Disconnect("Через этот сервер сайты не ответили. TUN не запущен. Выберите другой сервер. Код 13.");break;
   case 15:Disconnect("До включения TUN сервер отвечал. Попробуйте системный прокси в «Сети». Код 15.");break;
   case 11:Disconnect("Нет ответа от двух сайтов. Попробуйте другой сервер. Код 11.");break;
   case 12:Disconnect("Прокси работает, TUN не отвечает. В «Сети» попробуйте системный прокси. Код 12.");break;
   case 7:Disconnect("Не найден IP сервера. Выберите другой DNS-резолвер в настройках сети.");break;
   case 8:Disconnect("Порт 7897 занят или недоступен. Проверьте другие VPN и прокси.");break;
   case 9:Disconnect("Не удалось включить Kill Switch. Подключение отменено.");break;
   case 2:Disconnect("Ядро отклонило параметры профиля. Проверьте ссылку.");break;
   case 4:Disconnect("Запуск отменён в окне Windows.");break;
   default:Disconnect("Туннель остановлен. Подробности в журнале.");break;
  }
 }
}

