using System;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Linq;
using System.Diagnostics;
using System.Collections.Generic;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;
using System.Windows.Automation;
using Map=System.Collections.Generic.Dictionary<string,object>;

partial class Gudini {
 public class Volume {public long down,up;}
 public class Peer {
  public string network{get;set;} public string host{get;set;}
  public string destinationIP{get;set;} public string destinationPort{get;set;} public string process{get;set;}
 }
 public class Flow {public Peer metadata{get;set;} public long download{get;set;} public long upload{get;set;}}
 public class Snapshot {public long downloadTotal,uploadTotal;public List<Flow> connections{get;set;}}
 sealed class Meter {
  public readonly int port;
  public readonly string secret;
  public Snapshot sample;
  public Volume total=new Volume();
  public int generation;
  public bool pending,failed;
  public DateTime next;
  public Meter(int number,string token){port=number;secret=token;}
  public static Meter Create(){
   var socket=new TcpListener(IPAddress.Loopback,0);
   try{socket.Start();return new Meter(((IPEndPoint)socket.LocalEndpoint).Port,Guid.NewGuid().ToString("N"));}
   finally{socket.Stop();}
  }
  public string Configure(string config){
   var root=json.Deserialize<Map>(config);
   root["experimental"]=new {clash_api=new {external_controller="127.0.0.1:"+port,secret=secret}};
   return json.Serialize(root);
  }
  public Snapshot Read(){
   var request=(HttpWebRequest)WebRequest.Create("http://127.0.0.1:"+port+"/connections");
   request.Proxy=null;request.AllowAutoRedirect=false;request.Timeout=request.ReadWriteTimeout=1800;
   request.Headers[HttpRequestHeader.Authorization]="Bearer "+secret;
   using(var response=request.GetResponse())
   using(var stream=response.GetResponseStream())
   using(var data=new MemoryStream()){
    byte[] buf=new byte[16384];int n;
    while((n=stream.Read(buf,0,buf.Length))>0){
     if(data.Length+n>16777216)throw new InvalidDataException();
     data.Write(buf,0,n);
    }
    var parser=new JavaScriptSerializer{MaxJsonLength=16777216,RecursionLimit=24};
    return parser.Deserialize<Snapshot>(Encoding.UTF8.GetString(data.ToArray()));
   }
  }
  public void Record(Snapshot value,int epoch,Volume day){
   var old=generation==epoch?sample:null;
   long down=value.downloadTotal-(old==null?0:old.downloadTotal);
   long up=value.uploadTotal-(old==null?0:old.uploadTotal);
   if(down<0)down=value.downloadTotal;
   if(up<0)up=value.uploadTotal;
   day.down+=down;day.up+=up;total.down+=down;total.up+=up;
   sample=value;generation=epoch;failed=false;
  }
 }
 static string TrafficPath(){return Path.Combine(Path.GetDirectoryName(file),"traffic.json");}
 static Dictionary<string,Volume> history=new Dictionary<string,Volume>();
 static DateTime lastTrafficSave;
 static string Today(){return DateTime.Now.ToString("yyyy-MM-dd",System.Globalization.CultureInfo.InvariantCulture);}
 static void SaveTraffic(){
  if(testing||history.Count==0)return;
  var path=TrafficPath();var temp=path+"."+Guid.NewGuid().ToString("N")+".tmp";
  try{
   Directory.CreateDirectory(Path.GetDirectoryName(path));
   File.WriteAllText(temp,json.Serialize(history));
   if(File.Exists(path))File.Replace(temp,path,null);else File.Move(temp,path);
   lastTrafficSave=DateTime.UtcNow;
  }catch(Exception e){Failure("Статистика",e);}
  finally{try{if(File.Exists(temp))File.Delete(temp);}catch{}}
 }
 static async void PollMeter(Session owner){
  var meter=owner.meter;
  if(meter.pending||meter.next>DateTime.UtcNow)return;
  int epoch=owner.generation;
  meter.pending=true;meter.next=DateTime.UtcNow.AddSeconds(2);
  try{
   var current=await Task.Run(()=>meter.Read());
   if(session!=owner||owner.generation!=epoch||owner.status!=1)return;
   string day=Today();
   if(!history.ContainsKey(day))history[day]=new Volume();
   meter.Record(current,epoch,history[day]);
   if(DateTime.UtcNow-lastTrafficSave>TimeSpan.FromSeconds(30))SaveTraffic();
  }catch(Exception e){
   if(!meter.failed)Failure("Счётчики ядра",e);
   meter.failed=true;
  }finally{meter.pending=false;}
 }
 static string SizeText(long count){
  double value=count;int i=0;
  string[] units={"Б","КБ","МБ","ГБ","ТБ"};
  while(value>=1024&&i<units.Length-1){value/=1024;i++;}
  return value.ToString("0.##")+" "+units[i];
 }
 static string Usage(Volume v){return "↓  "+SizeText(v.down)+"     ↑  "+SizeText(v.up);}
 static string ConnectionStatus(){
  if(session==null)return "VPN отключён.";
  if(session.status!=1)return state.Text;
  if(session.meter.failed)return "Ядро не передало данные. Повторяем запрос…";
  return session.meter.sample==null?"Получаем данные ядра…":"";
 }
 static string TrafficText(){
  var text=new StringBuilder("Сеанс     ");
  text.AppendLine(session==null?"—":Usage(session.meter.total));
  if(session!=null&&ConnectionStatus()!="")text.AppendLine(ConnectionStatus());
  Volume today;
  text.AppendLine("Сегодня     "+Usage(history.TryGetValue(Today(),out today)?today:new Volume()));
  text.AppendLine().AppendLine("История по дням");
  foreach(var pair in history.OrderByDescending(x=>x.Key))text.AppendLine(pair.Key+"      "+Usage(pair.Value));
  if(history.Count==0)text.AppendLine("Пока нет данных.");
  return text.ToString();
 }
 static string FlowsText(){
  var status=ConnectionStatus();if(status!="")return status;
  var list=session.meter.sample.connections;
  if(list==null||list.Count==0)return "Сейчас нет активных соединений.";
  var result=new StringBuilder("Активных соединений — "+list.Count+Environment.NewLine);
  foreach(var c in list.OrderByDescending(f=>f.download+f.upload).Take(250)){
   var m=c.metadata;if(m==null)continue;
   string host=String.IsNullOrEmpty(m.host)?m.destinationIP:m.host;
   result.AppendLine().AppendLine((m.network??"").ToUpperInvariant()+"   "+host+":"+m.destinationPort+"    "+m.process);
   result.AppendLine("↓  "+SizeText(c.download)+"     ↑  "+SizeText(c.upload));
  }
  if(list.Count>250)result.AppendLine("Показаны 250 соединений с наибольшим объёмом трафика.");
  return result.ToString();
 }
 static string RecentLog(){
  if(!File.Exists(journal))return "Журнал пока пуст.";
  using(var f=new FileStream(journal,FileMode.Open,FileAccess.Read,FileShare.ReadWrite|FileShare.Delete))
  using(var reader=new StreamReader(f,Encoding.UTF8)){
   if(f.Length>65536){f.Seek(-65536,SeekOrigin.End);reader.ReadLine();}
   return String.Join(Environment.NewLine,reader.ReadToEnd().Split(new[]{'\r','\n'},StringSplitOptions.RemoveEmptyEntries).Reverse().Take(250));
  }
 }
 static readonly string[] miscNames={"Журнал","Соединения","Статистика трафика","Папка конфигов","Проверить соединение","FAQ","Сбросить приложение","О программе"};
 static void MiscOptions(){
  if(!testing&&File.Exists(TrafficPath())){
   try{history=json.Deserialize<Dictionary<string,Volume>>(File.ReadAllText(TrafficPath()))??new Dictionary<string,Volume>();}
   catch(Exception e){Failure("Чтение статистики",e);}
  }
  string[] icons={"\uE9D9","\uE968","\uE9D2","\uE8B7","\uE90F","\uE897","\uE7BA","\uE946"};
  string[] hints={"События и ошибки ядра в реальном времени","Активные сеансы","За сеанс, сегодня и по дням","Профили, настройки и журналы","Проверить профиль, ядро и доступ в интернет через VPN","Частые вопросы и решения","Удалить подписки, ключи, правила, настройки и историю трафика","Gudini v"+CurrentBuild+"   ·   "+Edition+"   ·   sing-box 1.14.9   ·   Xray 26.11.9   ·   Mihomo 1.19.35"};
  for(int i=0;i<miscNames.Length;i++){
   int index=i;
   ActionRow(miscTab,icons[i],miscNames[i],hints[i],"›",()=>OpenMisc(index));
  }
 }
 static Border MiscRow(Setting item){
  bool danger=item.Title==miscNames[6];
  var line=new DockPanel{Margin=new Thickness(16,10,20,10)};
  var symbol=Glyph(item.Icon,18);
  symbol.Foreground=danger?new SolidColorBrush(prefs.Light?Colors.Firebrick:Colors.LightCoral):ColorOf("#CBB3FF");
  line.Children.Add(new Border{Width=42,Height=42,Background=danger?new SolidColorBrush(Color.FromArgb(42,240,75,85)):ColorOf("#30264B"),CornerRadius=new CornerRadius(12),Child=symbol,Margin=new Thickness(0,0,15,0)});
  var arrow=Glyph("\uE76C",14);arrow.Foreground=ColorOf("#B6ACC9");DockPanel.SetDock(arrow,Dock.Right);line.Children.Add(arrow);
  var labels=new StackPanel{VerticalAlignment=VerticalAlignment.Center};
  labels.Children.Add(new TextBlock{Text=item.Title,FontWeight=FontWeights.SemiBold,Foreground=ColorOf("#F6F4FF"),FontSize=15});
  labels.Children.Add(new TextBlock{Text=item.Description,Margin=new Thickness(0,4,0,0),Style=(Style)win.FindResource("hint")});
  line.Children.Add(labels);
  var button=new Button{Content=line,Padding=new Thickness(0),Background=Brushes.Transparent,HorizontalContentAlignment=HorizontalAlignment.Stretch,Height=66};
  button.Style=(Style)win.FindResource("MiscAction");
  AutomationProperties.SetName(button,item.Title);
  button.Click+=(s,e)=>item.Run();
  return new Border{Child=button,Background=optionFill,BorderBrush=ColorOf("#302A43"),BorderThickness=new Thickness(1),CornerRadius=new CornerRadius(15),Margin=new Thickness(0,0,0,9)};
 }
}
partial class Gudini {
 static void OpenMisc(int index){
  if(index==4){if(diagnosis==null){diagnosis=new DiagnosisPanel();diagnosis.Open();}return;}
  if(index==6){ResetApplication();return;}
  if(index==3){
   try{
    string dir=Path.GetDirectoryName(file);
    Directory.CreateDirectory(dir);
    Process.Start(new ProcessStartInfo(dir){UseShellExecute=true});
   }catch(Exception e){Failure("Папка конфигов",e);info.Text="Не удалось открыть папку конфигов.";}
   return;
  }
  ShowDetail(index);
 }
 static string DetailText(int index){
  switch(index){
   case 0:return RecentLog();
   case 1:return FlowsText();
   case 2:return TrafficText();
   case 5:return
    "Как добавить подписку или ключ?\nОткройте «Подписки», вставьте HTTPS-ссылку или ключ VLESS, VMess, Trojan, Shadowsocks, Hysteria2, WireGuard или AmneziaWG и нажмите «Добавить и сохранить».\n\n"+
    "Почему подписка не загружается?\nПроверьте ссылку и лимит устройств у провайдера. Код ошибки можно найти в журнале.\n\n"+
    "Как сменить сервер?\nВыберите другой сервер в списке или на карточке. Если VPN подключён или подключается, Gudini переключится автоматически. Если включены горячие клавиши, Ctrl + Alt + N переключает сервер.\n\n"+
    "Почему пинг не отвечает?\nTCP проверяет порт сервера. Для UDP он недоступен. VPN измеряет повторный HTTPS-запрос, VPN (полный) учитывает установку соединения. Если оба тестовых сайта недоступны, появится «Нет ответа». При Kill Switch проверяется только выбранный сервер.\n\n"+
    "Чем TUN отличается от прокси?\nTUN направляет трафик компьютера через VPN. Системный прокси работает в приложениях, которые учитывают параметры Windows.\n\n"+
    "Как выйти из Gudini?\nНажмите правой кнопкой на значок в трее и выберите «Выход». Это отключит VPN.";
   default:return "Gudini v"+CurrentBuild.ToString()+"   ·   "+Edition+" x64\n\nЯдра подключения\nsing-box 1.14.9   ·   Xray 26.11.9   ·   Mihomo 1.19.35\n\nПротоколы и режимы\nVLESS, XHTTP, VMess, Trojan, Shadowsocks, Hysteria2, WireGuard, AmneziaWG, TUN, HTTP и SOCKS5\n\nПрофили зашифрованы для текущей учётной записи Windows. Лицензии компонентов находятся в папке core.";
  }
 }
 static void ShowDetail(int index){
  var dialog=new Window{Owner=win,Title="Gudini · "+miscNames[index],WindowStartupLocation=WindowStartupLocation.CenterOwner,
   Width=735,Height=530,MinWidth=490,MinHeight=300,Background=ColorOf("#0D0C16"),Foreground=ColorOf("#F6F4FF"),FontFamily=win.FontFamily,FontSize=14};
  var body=new DockPanel{Margin=new Thickness(22)};dialog.Content=body;
  var title=new TextBlock{Text=miscNames[index],FontSize=23,FontWeight=FontWeights.Bold,Margin=new Thickness(0,0,0,14)};
  DockPanel.SetDock(title,Dock.Top);body.Children.Add(title);
  var footer=new TextBlock{Text=new[]{"Новые события сверху · последние 250 записей","Данные ядра обновляются каждые 2 секунды","↓ Получено     ↑ Отправлено     ·     Все режимы и маршруты ядра","","","","",""}[index],Foreground=ColorOf("#B6ACC9"),Margin=new Thickness(0,12,0,0)};
  DockPanel.SetDock(footer,Dock.Bottom);body.Children.Add(footer);
  if(index==0){
   var copy=new Button{Content="Скопировать диагностику",Height=36,HorizontalAlignment=HorizontalAlignment.Right,
    Style=(Style)win.FindResource(typeof(Button)),Background=ColorOf("#30264B"),Foreground=ColorOf("#F6F4FF"),Margin=new Thickness(0,12,0,0)};
   copy.Click+=(s,e)=>{
    try{Clipboard.SetText(ConnectionReport(RecentLog()));footer.Text="Скопировано без адресов, ссылок и ключей.";}
    catch{footer.Text="Не удалось скопировать. Попробуйте ещё раз.";}
   };
   DockPanel.SetDock(copy,Dock.Bottom);body.Children.Add(copy);
  }
  var text=new TextBox{IsReadOnly=true,TextWrapping=TextWrapping.Wrap,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,
   BorderThickness=new Thickness(0),Background=Brushes.Transparent,Foreground=ColorOf("#F6F4FF"),FontSize=index==0?13:15};
  body.Children.Add(new Border{Child=text,CornerRadius=new CornerRadius(14),Background=ColorOf("#191726"),Padding=new Thickness(15),BorderThickness=new Thickness(1),BorderBrush=ColorOf("#302A43")});
  DateTime lastWrite=DateTime.MinValue;
  long logLength=-1;
  Action redraw=()=>{
   try{
    if(dialog.WindowState==WindowState.Minimized||text.SelectionLength!=0)return;
    var fileInfo=index==0?new FileInfo(journal):null;
    if(fileInfo!=null&&fileInfo.Exists&&fileInfo.Length==logLength&&fileInfo.LastWriteTimeUtc==lastWrite)return;
    string value=DetailText(index);
    if(fileInfo!=null&&fileInfo.Exists){logLength=fileInfo.Length;lastWrite=fileInfo.LastWriteTimeUtc;}
    else logLength=-1;
    if(value!=text.Text){
     double offset=text.VerticalOffset;text.Text=value;text.ScrollToVerticalOffset(offset);
    }
   }catch(Exception){text.Text="Не удалось прочитать данные.";}
  };
  var timer=new DispatcherTimer{Interval=TimeSpan.FromSeconds(1)};
  timer.Tick+=(s,e)=>redraw();
  dialog.PreviewKeyDown+=(s,e)=>{if(e.Key==Key.Escape)dialog.Close();};
  dialog.Loaded+=(s,e)=>{redraw();if(index<=2)timer.Start();};
  dialog.Closed+=(s,e)=>timer.Stop();
  dialog.ShowDialog();
 }
 static void ClearStoredData(string dir){
  foreach(string relative in new[]{"profile.bin","subscriptions.bin","settings.json","traffic.json",Path.Combine("logs","luma.log.1"),Path.Combine("logs","luma.log")})
   try{File.Delete(Path.Combine(dir,relative));}catch(DirectoryNotFoundException){}
 }
 static void ResetApplication(){
  if(testing)return;
  if(running||busy||stopping||switchingServer){info.Text="Отключите VPN и дождитесь завершения загрузки перед сбросом.";return;}
  if(MessageBox.Show(win,"Удалить все подписки, ключи, настройки, правила приложений, историю трафика и журналы Gudini? Автозапуск будет отключён. Экспортированные копии и исходные фотографии останутся. Отменить удаление нельзя.","Сбросить приложение",MessageBoxButton.YesNo,MessageBoxImage.Warning,MessageBoxResult.No)!=MessageBoxResult.Yes)return;
  if(running||busy||stopping||switchingServer||closing)return;
  try{
   SetStartup(false);BindKeys(false);
   lock(logLock)ClearStoredData(Path.GetDirectoryName(file));
   history.Clear();pictures.Clear();folded.Clear();searchFolded.Clear();
   prefs=new Preferences();descending=false;library=new Library();
   deferredProfile=false;priorMessage="";notified=false;
   ResetDraft();LoadActive();category=0;query.Clear();ApplySettings();SetScreen(false,true);
   info.Text="Приложение сброшено. Добавьте подписку или ключ.";
  }catch(Exception e){Failure("Сброс приложения",e);info.Text="Сброс не завершён. Проверьте доступ к файлам и повторите попытку.";}
 }
 static void TestLocalCounters(){
  var server=new TcpListener(IPAddress.Loopback,0);
  server.Start();
  try{
   var m=Meter.Create();
   int localPort=Meter.Create().port;
   int remotePort=((IPEndPoint)server.LocalEndpoint).Port;
   int vlessPort=Meter.Create().port;
   string user=Guid.NewGuid().ToString();
   var saved=prefs.Network;
   string cfg;
   try{
    prefs.Network=new NetworkOptions{Tun=false};
    var root=json.Deserialize<Map>(Parse("vless://"+user+"@127.0.0.1:"+vlessPort+"?type=tcp",IPAddress.Loopback,localPort));
    var inbound=new {type="vless",tag="test-server",listen="127.0.0.1",listen_port=vlessPort,users=new[]{new {uuid=user}}};
    root["inbounds"]=new object[]{((System.Collections.IList)root["inbounds"])[0],inbound};
    root["outbounds"]=new object[]{((System.Collections.IList)root["outbounds"])[0],new {type="direct",tag="sink"}};
    root["route"]=new {default_domain_resolver="bootstrap",final="vpn",rules=new[]{new {inbound="test-server",action="route",outbound="sink"}}};
    cfg=json.Serialize(root);
   }finally{prefs.Network=saved;}
   Launch("run",m.Configure(cfg));
   WaitUi(()=>ready||proc.HasExited);
   Require(ready,"meter core");
   using(var client=new TcpClient("127.0.0.1",localPort)){
    client.ReceiveTimeout=3000;
    var stream=client.GetStream();
    stream.Write(new byte[]{5,1,0},0,3);
    Require(stream.ReadByte()==5&&stream.ReadByte()==0,"meter handshake");
    stream.Write(new byte[]{5,1,0,1,127,0,0,1,(byte)(remotePort>>8),(byte)remotePort},0,10);
    var reader=new BinaryReader(stream);
    var reply=reader.ReadBytes(10);
    Require(reply.Length==10&&reply[1]==0,"meter local route");
    stream.WriteByte(42);
    WaitUi(()=>server.Pending());
    using(var peer=server.AcceptTcpClient()){
     peer.ReceiveTimeout=3000;
     Require(peer.GetStream().ReadByte()==42,"meter upload");
     peer.GetStream().WriteByte(43);
     Require(stream.ReadByte()==43,"meter download");
     var sample=m.Read();
     Require(sample.connections.Count>=2&&sample.connections.Any(f=>f.metadata.destinationPort==remotePort.ToString())&&sample.downloadTotal>0&&sample.uploadTotal>0,"live traffic");
    }
   }
  }finally{server.Stop();ReleaseCores();}
 }
 static void TestMisc(){
  var report=ConnectionReport("Подключение не выполнено | код 14\nОШИБКА | WinHTTP | проверка ответа | 12002\nvless://secret@example.org\nПодключение VPN | TUN | сервер № 2\nПроверка до TUN успешна");
  Require(report.Contains("14")&&report.Contains("12002")&&!report.Contains("example.org")&&!report.Contains("успешна"),"private diagnostics");
  TestLocalCounters();
  categories[miscTab].RaiseEvent(new RoutedEventArgs(Button.ClickEvent));win.UpdateLayout();
  Require(categories.Count==6&&optionsPanel.Children.Count==8,"misc navigation");
  RenderExample("misc.png");
  OpenMisc(4);win.UpdateLayout();
  Require(diagnosis!=null&&!Find<Grid>("Workspace").IsEnabled,"embedded check");
  RenderExample("diagnosis.png");
  diagnosis.Dismiss();
  Require(Find<Grid>("Workspace").IsEnabled&&category==miscTab,"return to misc");
  var view=Find<ScrollViewer>("SettingsScroll");view.ScrollToEnd();win.UpdateLayout();RenderExample("misc-more.png");
  query.Text="FAQ";Require(optionsPanel.Children.OfType<Border>().Count()==1,"misc search");query.Clear();
  var m=Meter.Create();var day=new Volume();
  m.Record(new Snapshot{downloadTotal=110,uploadTotal=20},1,day);
  m.Record(new Snapshot{downloadTotal=180,uploadTotal=25},1,day);
  m.Record(new Snapshot{downloadTotal=15,uploadTotal=5},2,day);
  Require(day.down==195&&day.up==30&&m.total.up==30,"counter restart");
  Require(DetailText(1).Contains("отключён")&&DetailText(5).Contains("VLESS")&&DetailText(2).Contains("Сегодня"),"detail panels");
  var dir=Path.Combine(Path.GetTempPath(),"Gudini-test-"+Guid.NewGuid().ToString("N"));
  Directory.CreateDirectory(dir);
  var keep=Path.Combine(dir,"keep.gudini");
  try{
   File.WriteAllText(keep,"backup");
   foreach(string name in new[]{"settings.json","profile.bin","subscriptions.bin","traffic.json"})File.WriteAllText(Path.Combine(dir,name),"test");
   ClearStoredData(dir);Require(File.Exists(keep)&&Directory.GetFiles(dir).Length==1,"reset scope");
  }finally{if(File.Exists(keep))File.Delete(keep);Directory.Delete(dir);}
 }
}
partial class Gudini {
 static DiagnosisPanel diagnosis;
 sealed class DiagnosisPanel {
  readonly Grid layer=new Grid{Background=new SolidColorBrush(Color.FromArgb(179,6,5,16))};
  readonly IInputElement previous=Keyboard.FocusedElement;
  readonly StackPanel checks=new StackPanel();
  readonly TextBlock heading=new TextBlock{FontSize=21,FontWeight=FontWeights.Bold};
  readonly TextBlock note=new TextBlock{Margin=new Thickness(0,5,0,0),TextWrapping=TextWrapping.Wrap,Foreground=ColorOf("#B8AFD1")};
  readonly Button primary=new Button{Background=(Brush)win.FindResource("Accent"),Foreground=ColorOf("#211437"),Height=43,MinWidth=185};
  readonly Button close=new Button{Content="Закрыть",Height=43,MinWidth=105,Margin=new Thickness(0,0,10,0)};
  readonly TextBlock[] values=new TextBlock[4],symbols=new TextBlock[4];
  readonly DispatcherTimer watch=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(350)};
  Session observed;
  int phase=-1,revision;
  bool checking;
  public void Open(){
   KeyboardNavigation.SetTabNavigation(layer,KeyboardNavigationMode.Cycle);
   KeyboardNavigation.SetControlTabNavigation(layer,KeyboardNavigationMode.Cycle);
   var panel=new StackPanel();
   var card=new Border{Child=panel,Width=540,VerticalAlignment=VerticalAlignment.Center,HorizontalAlignment=HorizontalAlignment.Center,
    CornerRadius=new CornerRadius(24),Padding=new Thickness(25,21,25,24),Background=ColorOf("#151421"),
    BorderThickness=new Thickness(1),BorderBrush=ColorOf("#50426B"),
    Effect=new System.Windows.Media.Effects.DropShadowEffect{BlurRadius=36,ShadowDepth=8,Opacity=.38}};
   layer.Children.Add(card);
   var top=new DockPanel{Margin=new Thickness(0,0,0,16)};
   var cross=ActionButton("\uE8BB","Закрыть (Esc)",Dismiss);
   AutomationProperties.SetName(cross,"Закрыть проверку");
   DockPanel.SetDock(cross,Dock.Right);top.Children.Add(cross);
   top.Children.Add(new TextBlock{Text="Проверка соединения",VerticalAlignment=VerticalAlignment.Center,FontSize=22,FontWeight=FontWeights.Bold});
   panel.Children.Add(top);
   var banner=new DockPanel();
   var wave=new System.Windows.Shapes.Path{Data=Geometry.Parse("M 0,15 L 8,15 13,4 20,27 26,10 30,15 38,15"),Stroke=ColorOf("#211437"),StrokeThickness=2.7,StrokeLineJoin=PenLineJoin.Round,VerticalAlignment=VerticalAlignment.Center,HorizontalAlignment=HorizontalAlignment.Center};
   banner.Children.Add(new Border{Background=(Brush)win.FindResource("Accent"),CornerRadius=new CornerRadius(17),Width=58,Height=58,Child=wave,Margin=new Thickness(0,0,16,0)});
   var summary=new StackPanel{VerticalAlignment=VerticalAlignment.Center};
   summary.Children.Add(heading);summary.Children.Add(note);banner.Children.Add(summary);
   panel.Children.Add(new Border{Background=new LinearGradientBrush(Tone("#30234D"),Tone("#221E35"),20),CornerRadius=new CornerRadius(17),Padding=new Thickness(17),Child=banner});
   string[] labels={"Профиль","Ядро sing-box","Локальный прокси","Интернет через VPN"};
   for(int i=0;i<4;i++){
    var row=new DockPanel{Height=45};
    symbols[i]=Glyph("\uECCA",15);symbols[i].Width=28;symbols[i].Margin=new Thickness(0,0,9,0);
    row.Children.Add(symbols[i]);
    values[i]=new TextBlock{VerticalAlignment=VerticalAlignment.Center,FontSize=13,FontWeight=FontWeights.SemiBold};
    DockPanel.SetDock(values[i],Dock.Right);row.Children.Add(values[i]);
    row.Children.Add(new TextBlock{Text=labels[i],VerticalAlignment=VerticalAlignment.Center,FontWeight=FontWeights.SemiBold});
    checks.Children.Add(new Border{Child=row,BorderBrush=ColorOf("#2C273D"),BorderThickness=new Thickness(0,0,0,i==3?0:1)});
   }
   panel.Children.Add(new Border{Child=checks,Margin=new Thickness(0,14,0,0),Padding=new Thickness(10,3,16,3),Background=ColorOf("#191726"),BorderBrush=ColorOf("#302A43"),BorderThickness=new Thickness(1),CornerRadius=new CornerRadius(16)});
   panel.Children.Add(new TextBlock{Text="Проверка HTTPS · Google и резервный адрес Cloudflare",Foreground=ColorOf("#A79EC0"),FontSize=12,Margin=new Thickness(3,10,0,19)});
   var buttons=new StackPanel{Orientation=Orientation.Horizontal,HorizontalAlignment=HorizontalAlignment.Right};
   buttons.Children.Add(close);buttons.Children.Add(primary);panel.Children.Add(buttons);
   close.Click+=(s,e)=>Dismiss();
   primary.Click+=(s,e)=>{
    if(checking)return;
    if(config==null&&!running){Dismiss();SetScreen(false,true);return;}
    if(!running){
     if(busy||stopping)return;
     Connect();
    }
    Refresh(true);
   };
   layer.MouseLeftButtonDown+=(s,e)=>{if(e.OriginalSource==layer){e.Handled=true;Dismiss();}};
   Find<Grid>("Root").Children.Add(layer);
   Find<Grid>("Workspace").IsEnabled=false;
   watch.Tick+=(s,e)=>Refresh(false);watch.Start();
   Refresh(true);close.Focus();
  }
  public void Dismiss(){
   if(diagnosis!=this)return;
   revision++;watch.Stop();diagnosis=null;
   Find<Grid>("Root").Children.Remove(layer);
   Find<Grid>("Workspace").IsEnabled=true;
   if(previous!=null)Keyboard.Focus(previous);
   OfferUpdate();
  }
  void Step(int i,string value,int kind){
   var color=kind==1?new SolidColorBrush(prefs.Light?Color.FromRgb(14,115,91):Color.FromRgb(103,224,182)):
    kind==2?new SolidColorBrush(prefs.Light?Colors.Firebrick:Colors.LightCoral):ColorOf(kind==3?"#CBB3FF":"#A79EC0");
   symbols[i].Text=new[]{"\uECCA","\uE73E","\uE7BA","\uE895"}[kind];
   symbols[i].Foreground=values[i].Foreground=color;values[i].Text=value;
  }
  void Summary(string title,string description,string action){
   heading.Text=title;note.Text=description;primary.Content=action;
   primary.IsEnabled=!checking&&!stopping&&!busy;
  }
  bool Current(int stamp){return diagnosis==this&&revision==stamp&&session==observed&&observed!=null&&observed.status==1&&!closing;}
  async void Refresh(bool force){
   int status=stopping?-2:session==null?-1:session.status;
   if(!force&&observed==session&&phase==status){primary.IsEnabled=!checking&&!busy&&!stopping;return;}
   int stamp=++revision;observed=session;phase=status;
   bool wasStarting=checking&&status==-1;
   checking=false;
   for(int i=1;i<4;i++)Step(i,"Не проверено",0);
   Step(0,config==null?"Не выбран":"Готов",config==null?2:1);
   if(config==null){Summary("Нет профиля","Добавьте подписку или ключ сервера.","К подпискам");return;}
   if(status<0){
    Summary(wasStarting?"Проверка прервана":"VPN отключён",wasStarting?"Проверьте журнал или повторите подключение.":"Подключитесь к выбранному серверу, чтобы проверить доступ в интернет.","Подключить и проверить");return;
   }
   checking=true;
   if(status!=1){Step(1,"Ожидание",3);Summary(state.Text,"Проверка начнётся, когда туннель будет готов.","Ожидание…");return;}
   var owner=observed;
   Summary("Проверяем соединение","Проверяем ядро, локальный прокси и ответ сайта.","Проверяем…");
   Step(1,"Проверка…",3);
   bool coreOk=true;
   try{await Task.Run(()=>owner.meter.Read());}catch{coreOk=false;}
   if(!Current(stamp))return;
   Step(1,coreOk?"Отвечает":"Нет данных",coreOk?1:2);
   Step(2,"Проверка…",3);
   bool port=await Task.Run(()=>{
    try{using(var c=new TcpClient("127.0.0.1",MixedPort))return c.Connected;}catch{return false;}
   });
   if(!Current(stamp))return;
   Step(2,port?"Порт 7897 доступен":"Нет ответа",port?1:2);
   if(!port){checking=false;Summary("Прокси не отвечает","Переподключитесь к VPN и проверьте порт 7897.","Проверить снова");return;}
   Step(3,"Проверка…",3);
   bool ok=await Task.Run(()=>CheckLink());
   if(!Current(stamp))return;
   Step(3,ok?"Доступен":"Нет ответа",ok?1:2);
   checking=false;
   if(!ok)Summary("Сайт не ответил","Попробуйте другой сервер. Возможно, недоступен сам проверочный сайт.","Проверить снова");
   else Summary("Интернет доступен",coreOk?"HTTPS-запрос через VPN прошёл успешно.":"Сайт ответил, но счётчики ядра недоступны.","Проверить снова");
  }
 }
}

