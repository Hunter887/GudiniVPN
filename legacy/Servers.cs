using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Threading;
using System.Threading.Tasks;
using System.Web;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;

partial class Gudini {
 public class Node : INotifyPropertyChanged {
  public int Index,Port;
  public string Region="XX",Protocol="VLESS",FavoriteId="";
  public double MinRow {get{return prefs.Cards?96:0;}}
  public double FlagW {get{return prefs.Cards?54:39;}}
  public double FlagH {get{return prefs.Cards?38:28;}}
  public double NameSize {get{return prefs.Cards?18:15;}}
  public GridLength FlagWidth {get{return new GridLength(prefs.Flags?(prefs.Cards?74:58):0);}}
  public Visibility FlagVisible {get{return prefs.Flags?Visibility.Visible:Visibility.Collapsed;}}
  public Visibility DetailVisible {get{return prefs.Compact?Visibility.Collapsed:Visibility.Visible;}}
  public Visibility BarsVisible {get{return prefs.Bars?Visibility.Visible:Visibility.Collapsed;}}
  public Thickness RowPadding {get{return new Thickness(16,prefs.Compact?8:11,16,prefs.Compact?8:11);}}
  public System.Windows.Media.Brush Flag {get;set;}
  public string Number {get{return (Index+1).ToString("00");}}
  public string Name {get;set;}
  public string Host {get;set;}
  public string Detail {get;set;}
  public int Delay=-2;
  public int ManualVersion;
  public string PingText {get{return Delay==-5?"—":Delay==-4?"Только UDP":Delay==-2?"…":Delay==-3?"Пропущен":Delay<0?"Нет ответа":Delay==0?"<1 мс":Delay+" мс";}}
  public string PingHint {get{return PingHelp[Method];}}
  public string CardPing {get{return PingText;}}
  public string Tint {get{return Tone(Delay<0?"#A59ABF":Delay<100?"#DBC8FF":Delay<200?"#BE9FFF":"#A99BC4").ToString();}}
  public string Bars {get{return Delay<0?"M0 8 H11 V10 H0Z":"M0 9 h3 v4 h-3 Z"+(Delay<200?" M5 5 h3 v8 h-3 Z":"")+(Delay<100?" M10 1 h3 v12 h-3 Z":"");}}
  public event PropertyChangedEventHandler PropertyChanged;
  public void Set(int ms){
   Delay=ms;
   if(PropertyChanged!=null)PropertyChanged(this,new PropertyChangedEventArgs(null));
  }
  public Node(string raw,int i){
   Index=i;Name="Ошибка ссылки";Detail="Проверьте параметры сервера";Host="";
   Uri u;
   if(!Uri.TryCreate(raw,UriKind.Absolute,out u)||ProtocolName(u.Scheme)==""||u.Port<1||u.Host.Length==0)return;
   try{
    string title=u.Fragment.Length>1?Uri.UnescapeDataString(u.Fragment.Substring(1)).Trim():"";
    Region=Country(ref title);Flag=FlagFor(Region);
    Host=u.DnsSafeHost;Port=u.Port;
    Name=String.IsNullOrWhiteSpace(title)||title==u.Authority||title==Host?"Сервер № "+(i+1):title.Replace("\n"," ").Replace("\r"," ");
    var q=HttpUtility.ParseQueryString(u.Query);
    string proto=ProtocolName(u.Scheme);
    Protocol=proto+" · "+(q["type"]??"tcp").ToUpperInvariant();
    FavoriteId=FavoriteKey(u);
    Detail=(q["type"]??"tcp").ToUpperInvariant()+"   ·   "+(q["security"]??"none").ToUpperInvariant();
    if(u.Scheme!="vless"){
     if(proto=="WireGuard"||proto=="AmneziaWG")Protocol=proto+" · UDP";
     if(proto=="Hysteria2")Protocol=proto+" · QUIC";
     if(proto=="Shadowsocks")Protocol=proto;
     Detail=Protocol;
    }
   }catch{Host="";}
  }
 }
 static List<Node> all=new List<Node>();
 static ListBox rows;
 static TextBox search;
 static Button probe,sort;
 static Button pingCurrent;
 static Node probingNode;
 static TextBlock last;
 static DispatcherTimer minute;
 static int selected=-1;
 static volatile int revision;
 static bool refreshing,rendering,descending,testing;
 static string direct;
 static void InitServers(bool test){
  testing=test;
  rows=Find<ListBox>("Rows");search=Find<TextBox>("Search");last=Find<TextBlock>("Last");
  probe=Find<Button>("Probe");sort=Find<Button>("Sort");
  pingCurrent=Find<Button>("PingCurrent");
  Find<Button>("PingSelector").Click+=(s,e)=>OpenPingMenu();
  pingCurrent.Click+=(s,e)=>MeasureCurrent(true);
  InitCardView();
  minute=new DispatcherTimer{Interval=TimeSpan.FromMinutes(1)};
  minute.Tick+=(s,e)=>Measure();
  probe.Click+=(s,e)=>{minute.Stop();if(prefs.AutoPing)minute.Start();Measure(true);};
  sort.Click+=(s,e)=>{descending=!descending;if(prefs.RememberOrder){prefs.Reverse=descending;SaveSettings();}RenderRows();};
  search.TextChanged+=(s,e)=>RenderRows();
  Find<Button>("Reset").Click+=(s,e)=>{search.Clear();search.Focus();};
  rows.SelectionChanged+=(s,e)=>{
   var node=rows.SelectedItem as Node;
   if(rendering||editing||node==null||links.Count==0||node.Index==selected)return;
   SelectServer(node.Index);
  };
  ReplaceRows(null);
 }
 static void ReplaceRows(string single){
  probingNode=null;
  revision++;minute.Stop();direct=single;
  all=single!=null?new List<Node>{new Node(single,0)}:links.Select((x,i)=>new Node(x,i)).ToList();
  search.Clear();RenderRows();
  UpdateReloadButton();
  ShowPingActivity(false);
  last.Text=PingMode+"   ·   "+(prefs.AutoPing?"Автообновление раз в минуту":"Ручное обновление");
  if(!testing&&all.Count>0){
   if(prefs.AutoPing){
    minute.Start();
    int stamp=revision;
    win.Dispatcher.BeginInvoke(new Action(()=>{if(stamp==revision&&prefs.AutoPing)Measure();}));
   }
  }
 }
 // Refreshing an existing subscription must not start or reschedule a ping.
 static void RefreshSubscriptionRows(Profile profile,int index){
  bool same=links.SequenceEqual(profile.list);
  if(!same){
   var delays=new Dictionary<string,int>(StringComparer.Ordinal);
   foreach(var row in all){
    if(row.Index>=links.Count||row.Delay==-2)continue;
    delays[links[row.Index].Split('#')[0]]=row.Delay;
   }
   ResetMeasurements();
   links=profile.list.ToList();
   all=links.Select((link,i)=>{
    int delay;
    return new Node(link,i){Delay=delays.TryGetValue(link.Split('#')[0],out delay)?delay:-5};
   }).ToList();
  }
  selected=index;
  if(!running){
   legacyHwid=profile.hwid;
   bool was=loading;
   try{loading=true;Changed();}finally{loading=was;}
  }
  RenderRows();Details();UpdateReloadButton();
 }
 static void RenderRows(){
  string term=search.Text.Trim();
  Find<TextBlock>("Placeholder").Visibility=search.Text.Length==0?Visibility.Visible:Visibility.Collapsed;
  Find<Button>("Reset").Visibility=search.Text.Length==0?Visibility.Collapsed:Visibility.Visible;
  var visible=all.Where(x=>(prefs.Cards&&CountryName(x.Region).IndexOf(term,StringComparison.OrdinalIgnoreCase)>=0)||x.Name.IndexOf(term,StringComparison.OrdinalIgnoreCase)>=0||x.Host.IndexOf(term,StringComparison.OrdinalIgnoreCase)>=0||x.Detail.IndexOf(term,StringComparison.OrdinalIgnoreCase)>=0);
  var list=visible.OrderBy(PingOrder).ToList();
  rendering=true;
  rows.ItemsSource=list;
  rows.SelectedItem=list.FirstOrDefault(x=>x.Index==(direct==null?selected:0));
  rendering=false;
  RenderGroups(list);
  sort.Content=descending?"По пингу  ↓":"По пингу  ↑";
  sort.ToolTip=descending?"От большего к меньшему. Нажмите, чтобы начать с меньшего.":"От меньшего к большему. Нажмите, чтобы начать с большего.";
  sort.IsEnabled=all.Count>1;
  Find<TextBlock>("Count").Text=list.Count==all.Count?list.Count.ToString():list.Count+" / "+all.Count;
  Find<System.Windows.Controls.Border>("Empty").Visibility=list.Count==0?Visibility.Visible:Visibility.Collapsed;
  Find<TextBlock>("EmptyTitle").Text=all.Count>0?"Ничего не найдено":"Добавьте серверы";
  Find<TextBlock>("EmptyHint").Text=all.Count>0?"Попробуйте другое название или адрес.":"Откройте «Подписки» и добавьте ключ или ссылку на подписку.";
 }
 sealed class PingRoute {
  public readonly IPAddress Target;
  public readonly string Adapter;
  public PingRoute(IPAddress ip,string adapter){Target=ip;Adapter=adapter;}
 }
 static readonly string[] PingNames={"TCP","VPN","VPN (полный)"};
 static readonly string[] PingHelp={
  "Время соединения с портом. Доступ через VPN не проверяется.",
  "Время повторного HTTPS-запроса по открытому соединению через VPN.",
  "Первый HTTPS-запрос через VPN с установкой соединения и TLS."};
 static int Method {get{return prefs.PingMethod>=0&&prefs.PingMethod<PingNames.Length?prefs.PingMethod:1;}}
 static string PingMode {get{return PingNames[Method];}}
 static void UpdatePingSelector(){
  var button=Find<Button>("PingSelector");
  button.Content=PingMode+"   ▾";
  button.ToolTip=PingHelp[Method];
  pingCurrent.ToolTip="Обновить пинг · "+PingMode+"\n"+PingHelp[Method];
 }
 static void ChoosePing(int index){
  if(index==Method)return;
  prefs.PingMethod=index;
  ResetMeasurements();HideRefreshNotice();UpdatePingSelector();
  foreach(var node in all)node.Set(-2);
  Details();RenderRows();SaveSettings();
  minute.Stop();if(prefs.AutoPing&&all.Count>0&&!testing)minute.Start();
  if(!PingPending&&!stopping)Measure(true);
 }
 static void OpenPingMenu(){
  var button=Find<Button>("PingSelector");
  var menu=new ContextMenu{PlacementTarget=button,Placement=System.Windows.Controls.Primitives.PlacementMode.Bottom,
   Template=(ControlTemplate)win.FindResource("ResolverPopup"),VerticalOffset=4,MinWidth=185,
   FontFamily=win.FontFamily,FontSize=14,Background=button.Background,Foreground=ColorOf("#F6F4FF"),BorderBrush=ColorOf("#45356A")};
  for(int i=0;i<PingNames.Length;i++){
   int n=i;
   var item=new MenuItem{Header=PingNames[n],ToolTip=PingHelp[n],IsChecked=Method==n,
    Template=(ControlTemplate)win.FindResource("ResolverChoice"),Foreground=menu.Foreground,
    Background=ColorOf("#45356A"),BorderBrush=ColorOf("#CBB3FF"),Cursor=System.Windows.Input.Cursors.Hand};
   item.Click+=(o,e)=>ChoosePing(n);
   menu.Items.Add(item);
  }
  menu.IsOpen=true;
  if(testing){
   menu.UpdateLayout();
   Require(menu.Items.Count==3&&((MenuItem)menu.Items[Method]).IsChecked,"ping selector");
   menu.IsOpen=false;
  }
 }
 static bool PingPending {get{return session!=null&&session.status!=1;}}
 static Func<int> testPing;
 static readonly SemaphoreSlim pingSlots=new SemaphoreSlim(4);
 static int pingFinished;
 static void UpdatePingProgress(){
  var progress=Find<TextBlock>("PingProgress");
  progress.Text=pingFinished+"/"+all.Count;
  System.Windows.Automation.AutomationProperties.SetName(progress,"Проверено серверов "+pingFinished+" из "+all.Count);
 }
 static void ShowPingActivity(bool active){
  refreshing=active;
  probe.IsEnabled=!active&&all.Count>0;
  probe.Visibility=active?Visibility.Hidden:Visibility.Visible;
  Find<Border>("PingActivity").Visibility=active?Visibility.Visible:Visibility.Collapsed;
  var spin=(System.Windows.Media.RotateTransform)Find<System.Windows.Shapes.Path>("PingSpinner").RenderTransform;
  if(active){pingFinished=0;UpdatePingProgress();}
  spin.BeginAnimation(System.Windows.Media.RotateTransform.AngleProperty,active&&SystemParameters.ClientAreaAnimation?
   new System.Windows.Media.Animation.DoubleAnimation(0,360,TimeSpan.FromMilliseconds(850)){
    RepeatBehavior=System.Windows.Media.Animation.RepeatBehavior.Forever
   }:null);
 }
 static void ResetMeasurements(){
  revision++;probingNode=null;ShowPingActivity(false);
  last.Text=PingMode+"   ·   "+(prefs.AutoPing?"Автообновление раз в минуту":"Ручное обновление");
 }
 static async Task<int> MeasureNode(Node node,PingBatch batch){
  if(testPing!=null)return testPing();
  if(stopping||PingPending||!batch.Valid)return -1;
  bool active=session!=null&&node.Index==Math.Max(0,selected);
  var route=session!=null&&session.UsesTun?session.pingRoute:null;
  if(!active&&session!=null&&session.UsesTun&&(Net.Kill||route==null||String.IsNullOrEmpty(route.Adapter)))return -3;
  string raw=direct??links.ElementAtOrDefault(node.Index);
  if(String.IsNullOrEmpty(raw))return -1;
  int timeout=prefs.LongTimeout?8000:4000;
  bool tcp=Method==0;
  if(tcp&&(node.Protocol=="Hysteria2 · QUIC"||node.Protocol.EndsWith(" · UDP")))return -4;
  if(tcp&&session!=null&&session.UsesTun&&(route==null||String.IsNullOrEmpty(route.Adapter)))return -3;
  await pingSlots.WaitAsync();
  try{
   if(!batch.Valid)return -1;
   if(tcp)return await Task.Run(()=>batch.Tcp(node.Host,node.Port,route,active,timeout));
   return await Task.Run(()=>batch.Run(raw,route==null?null:route.Adapter,active,timeout));
  }catch(Exception e){Log("Пинг "+PingMode+" | "+e.GetType().Name);return -1;}
  finally{pingSlots.Release();}
 }
 static async void MeasureCurrent(bool manual=false){
  if(config==null||probingNode!=null||all.Count==0||stopping||PingPending)return;
  if(!manual&&prefs.PauseHidden&&!win.IsVisible)return;
  var node=all[Math.Max(0,selected)];
  if(manual)HideRefreshNotice();
  probingNode=node;
  node.ManualVersion++;
  Details();
  int stamp=revision;
  int ms;
  using(var batch=new PingBatch()){
   var echo=MeasureNode(node,batch);
   await Task.Delay(250);
   ms=await echo;
  }
   if(closing||stamp!=revision||probingNode!=node)return;
   probingNode=null;
   node.Set(ms);
   if(manual&&ms>=0)ShowRefreshNotice("Пинг обновлён");
   last.Text=PingMode+"   ·   "+node.PingText+"   ·   "+DateTime.Now.ToString("HH:mm:ss");
   Details();
   if(prefs.Cards||!visibleOrderMatches())RenderRows();
   Log(ms<0?"Пинг выбранного сервера | нет ответа":"Пинг выбранного сервера | "+ms+" мс");
 }
 static async Task Worker(Queue<Node> queue,PingBatch batch){
  while(batch.Valid&&queue.Count>0){
   var node=queue.Dequeue();
   if(node==probingNode){pingFinished++;UpdatePingProgress();continue;}
   int version=node.ManualVersion;
   if(node.Index==Math.Max(0,selected)&&session!=null){node.Set(-2);Details();}
   int ms=await MeasureNode(node,batch);
   if(!batch.Valid)return;
   pingFinished++;UpdatePingProgress();
   if(node!=probingNode&&node.ManualVersion==version){
    node.Set(ms);
    if(node.Index==Math.Max(0,selected))Details();
   }
  }
 }
 static async void Measure(bool manual=false){
  if(refreshing||all.Count==0||testing||stopping||PingPending)return;
  if(!manual&&(!prefs.AutoPing||prefs.PauseHidden&&!win.IsVisible))return;
  int stamp=revision;
  if(manual)HideRefreshNotice();
  ShowPingActivity(true);
  last.Text="Измеряем задержку…   ·   "+PingMode;
  try{
   var q=new Queue<Node>(all.OrderByDescending(n=>n.Index==Math.Max(0,selected)));
   using(var batch=new PingBatch()){
    var workers=Enumerable.Range(0,Math.Min(4,q.Count)).Select(i=>Worker(q,batch)).ToArray();
    await Task.WhenAll(workers);
   }
   if(stamp!=revision)return;
   Details();
   if(prefs.Cards||!visibleOrderMatches())RenderRows();
   last.Text=PingMode+"   ·   Обновлено в "+DateTime.Now.ToString("HH:mm:ss")+(prefs.AutoPing?"   ·   Каждую минуту":"");
   int replies=all.Count(x=>x.Delay>=0);
   if(manual&&replies>0)ShowRefreshNotice("Пинг обновлён");
   if(replies==0)last.Text=PingMode+(Method==0?"   ·   Нет доступных TCP-портов":"   ·   Нет ответа от тестовых сайтов");
   Log("Пинг | ответили "+replies+" из "+all.Count+" | "+PingMode);
  }catch(Exception e){Failure("Измерение пинга",e);if(stamp==revision)last.Text="Не удалось обновить пинг";}
  finally{if(stamp==revision)ShowPingActivity(false);}
 }
 static int PingOrder(Node node){
  return node.Delay<0?int.MaxValue:(descending?-node.Delay:node.Delay);
 }
 static bool visibleOrderMatches(){
  int previous=int.MinValue;
  foreach(Node node in rows.Items){
   int ms=PingOrder(node);
   if(ms<previous)return false;
   previous=ms;
  }
  return true;
 }
 static void TestTimer(){
  HideRefreshNotice();
  secret.Password="vless://11111111-2222-4444-8888-555555555555@127.0.0.1:443?security=tls";
  Require(all.Count==1&&all[0].Host=="127.0.0.1","direct profile");
  var frame=new DispatcherFrame();
  var watchdog=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(20)};
  var start=DateTime.UtcNow;
  testing=false;
  minute.Interval=TimeSpan.FromMilliseconds(80);
  watchdog.Tick+=(s,e)=>{if(all[0].Delay>=0||DateTime.UtcNow-start>TimeSpan.FromSeconds(4))frame.Continue=false;};
  watchdog.Start();minute.Start();Dispatcher.PushFrame(frame);
  minute.Stop();watchdog.Stop();minute.Interval=TimeSpan.FromMinutes(1);testing=true;
  Require(all[0].Delay>=0&&last.Text.Contains("Обновлено"),"timer + UI");
  Require(!noticeTimer.IsEnabled,"silent automatic ping");
  testing=false;
  try{
   probe.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
   WaitUi(()=>!refreshing&&noticeTimer.IsEnabled);
   Require(pingFinished==all.Count&&probe.IsEnabled&&!refreshing,"ping progress completed");
   Require(Find<TextBlock>("RefreshNoticeText").Text=="Пинг обновлён","manual list ping notice");
  }finally{testing=true;minute.Stop();HideRefreshNotice();}
 }
 static void Sample(){
  string root="vless://11111111-2222-4444-8888-555555555555@";
  string[] names={"Финляндия · Хельсинки","Германия · Франкфурт","Нидерланды · Амстердам","Швеция · Стокгольм","Польша · Варшава","США · Нью-Йорк","Япония · Токио"};
  string[] cities={"hel","fra","ams","sto","waw","nyc","tyo"};
  int[] ms={42,68,85,54,104,181,231};
  secret.Password="https://example.org/demo";savedUrl=secret.Password;
  links=names.Select((name,i)=>root+cities[i]+".example.org:443?security=tls&type="+(i%2==0?"xhttp":"tcp")+"#"+Uri.EscapeDataString(name)).ToList();
  Populate(1);
  for(int j=0;j<all.Count;j++)all[j].Set(ms[j]);
  RenderRows();
  Require(rows.Items.Cast<Node>().Select(n=>n.Delay).SequenceEqual(ms.OrderBy(x=>x))&&((Node)rows.SelectedItem).Index==1,"ascending");
  sort.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(rows.Items.Cast<Node>().Select(n=>n.Delay).SequenceEqual(ms.OrderByDescending(x=>x))&&visibleOrderMatches(),"descending");
  all[6].Set(-1);Require(!visibleOrderMatches(),"ping changed");RenderRows();
  Require(((Node)rows.Items[6]).Delay==-1&&((Node)rows.SelectedItem).Index==1,"offline last descending");
  sort.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(((Node)rows.Items[6]).Delay==-1&&visibleOrderMatches(),"offline last ascending");
  all[6].Set(ms[6]);
  search.Text="Токио";Require(rows.Items.Count==1&&selected==1,"search");
  search.Clear();RenderRows();
  Require(minute.Interval==TimeSpan.FromMinutes(1),"timer");
  PingBatch.Test();
  ShowPingActivity(true);
  var spinner=Find<System.Windows.Shapes.Path>("PingSpinner").RenderTransform;
  Require(!probe.IsEnabled&&Find<TextBlock>("PingProgress").Text=="0/"+all.Count,"ping started");
  if(SystemParameters.ClientAreaAnimation)WaitUi(()=>((System.Windows.Media.RotateTransform)spinner).Angle>20);
  pingFinished=3;UpdatePingProgress();
  win.UpdateLayout();RenderExample("ping-progress.png");
  ResetMeasurements();
  Require(probe.IsEnabled&&probe.Visibility==Visibility.Visible&&!spinner.HasAnimatedProperties&&Find<Border>("PingActivity").Visibility==Visibility.Collapsed,"ping cancelled");
  Details();
  last.Text="Пример списка   ·   Тестовые значения пинга";
 }
}

