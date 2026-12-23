using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Automation;
using System.Windows.Media.Imaging;
using System.Windows.Input;

partial class Gudini {
 public class Preferences {
  public bool Quiet,AutoConnect,AutoSubscriptions,Hotkeys;
  public List<AppRule> Rules; // Legacy settings
  public RouteBook Routing=new RouteBook();
  public NetworkOptions Network=new NetworkOptions();
  public bool Light,Glass,Black,Cards,Animate=true;
  public int Transparency=42;
  public string Accent="lavender",Photo="",Avatar="";
  public bool Art=true, Flags=true, Bars=true, Compact=false, LongTimeout=false;
  public bool ToTray=true, Notify=true, AutoPing=true, PauseHidden=false, RememberOrder=false, Reverse=false;
 }
 static Preferences prefs=new Preferences();
 static string settingsFile=Path.Combine(Path.GetDirectoryName(file),"settings.json");
 static string[] tabs={"Оформление","Сеть","Поведение","Обновления","Прочее","Все настройки"};
 static string[] tabIcons={"\uE790","\uE774","\uE713","\uE72C","\uE712","\uE8FD"};
 static List<Button> categories=new List<Button>();
 static List<Setting> options=new List<Setting>();
 const int miscTab=4,allTabs=5;
 static int category;
 static string priorMessage;
 static TextBox query;
 static StackPanel optionsPanel;
 sealed class Setting {
  public int Group;public string Title,Description,Icon;
  public Func<bool> Read;
  public Action<bool> Write;
  public Action Run;
  public string Caption;
  public Func<FrameworkElement> Editor;
 }
 static void Option(int group,string icon,string title,string description,Func<bool> read,Action<bool> write){
  options.Add(new Setting{Group=group,Icon=icon,Title=title,Description=description,Read=read,Write=write});
 }
 static void ActionRow(int group,string icon,string title,string description,string caption=null,Action run=null){
  options.Add(new Setting{Group=group,Icon=icon,Title=title,Description=description,Caption=caption,Run=run});
 }
 static void SaveSettings(){
  if(testing)return;
  try{
   WritePreferences(settingsFile);
   Log("Настройки сохранены");
  }catch(Exception e){Failure("Настройки",e);info.Text="Не удалось сохранить настройки. Изменения действуют до выхода.";}
 }
 static void WritePreferences(string destination){
  Directory.CreateDirectory(Path.GetDirectoryName(destination));
  var tmp=destination+"."+Guid.NewGuid().ToString("N")+".tmp";
  try{
   File.WriteAllText(tmp,json.Serialize(prefs));
   if(File.Exists(destination))File.Replace(tmp,destination,null);else File.Move(tmp,destination);
  }finally{if(File.Exists(tmp))File.Delete(tmp);}
 }
 static void ApplySettings(){
  Find<TextBlock>("ModeLabel").Text="VLESS   /   "+NetworkLabel();
  ApplyAppearance();Details();RenderRows();
  foreach(var n in all)n.Set(n.Delay);
  Find<Border>("ChosenFlag").Visibility=prefs.Flags&&config!=null?Visibility.Visible:Visibility.Collapsed;
  if(!prefs.AutoPing){minute.Stop();last.Text=PingMode+"   ·   Ручное обновление";}
  else if(all.Count>0&&!minute.IsEnabled&&!testing){minute.Start();Measure();}
 }
 static void SetScreen(bool show,bool subscriptions=false){
  if(busy&&show)return;
  CloseRouting();
  Find<Grid>("Dashboard").Visibility=show?Visibility.Collapsed:Visibility.Visible;
  Find<Grid>("Preferences").Visibility=show?Visibility.Visible:Visibility.Collapsed;
  Find<Button>("Settings").Visibility=show?Visibility.Collapsed:Visibility.Visible;
  Grid.SetColumn(Find<Button>("Back"),show?2:1);
  Find<Button>("Back").Visibility=show||subscriptions?Visibility.Visible:Visibility.Collapsed;
  Find<Button>("Subscriptions").Visibility=subscriptions?Visibility.Collapsed:Visibility.Visible;
  if(!show&&subscriptions!=(Find<Grid>("Manage").Visibility==Visibility.Visible))ShowMenu(subscriptions);
  AnimateSky();
  if(show){
   priorMessage=info.Text;info.Text="Изменения сохраняются автоматически на этом компьютере.";
   query.Clear();ShowOptions();if(Net.AutoNetwork)PreviewNetwork();
  }else{
   if(info.Text=="Изменения сохраняются автоматически на этом компьютере."||info.Text=="Чтобы изменить сетевой режим, отключите VPN.")info.Text=priorMessage;
  }
 }
 static TextBlock Glyph(string glyph,double size){
  return new TextBlock{Text=glyph,FontFamily=new FontFamily("Segoe MDL2 Assets"),FontSize=size,VerticalAlignment=VerticalAlignment.Center,HorizontalAlignment=HorizontalAlignment.Center};
 }
 static Border OptionRow(Setting item){
  if(item.Group==miscTab)return MiscRow(item);
  var line=new DockPanel();
  var icon=new Border{Width=42,Height=42,CornerRadius=new CornerRadius(12),Background=ColorOf("#30264B"),Margin=new Thickness(0,0,15,0),VerticalAlignment=VerticalAlignment.Center};
  var glyph=Glyph(item.Icon,18);glyph.Foreground=ColorOf("#CBB3FF");icon.Child=glyph;line.Children.Add(icon);
  if(item.Editor!=null){
   var custom=item.Editor();custom.VerticalAlignment=VerticalAlignment.Center;
   DockPanel.SetDock(custom,Dock.Right);line.Children.Add(custom);
  }else if(item.Read!=null){
   var control=new CheckBox{Style=(Style)win.FindResource("Option"),IsChecked=item.Read(),Margin=new Thickness(14,0,0,0)};
   AutomationProperties.SetName(control,item.Title);
   control.Click+=(s,e)=>{
    try{item.Write(control.IsChecked==true);}
    catch(Exception ex){
     control.IsChecked=item.Read();Failure("Изменение настройки",ex);
     info.Text=item.Title=="Горячие клавиши"?"Одна из комбинаций занята другой программой.":"Не удалось изменить настройку. Откройте журнал.";return;
    }
    if(item.Group!=2)ApplySettings();
    SaveSettings();if(item.Group<=1)RedrawOptions();
    if(item.Group==2)ScheduleSubscriptions();
    if(item.Group==1&&Net.AutoNetwork&&item.Title!="Автоопределение сети")PreviewNetwork();
   };
   DockPanel.SetDock(control,Dock.Right);line.Children.Add(control);
  }else if(item.Run!=null){
   var button=new Button{Content=item.Caption,Height=35,Margin=new Thickness(12,0,0,0),Foreground=ColorOf("#D3BFFF")};
   button.Click+=(s,e)=>item.Run();
   DockPanel.SetDock(button,Dock.Right);line.Children.Add(button);
  }
  var labels=new StackPanel{VerticalAlignment=VerticalAlignment.Center};
  labels.Children.Add(new TextBlock{Text=item.Title,FontWeight=FontWeights.SemiBold,FontSize=15});
  if(item.Description!=null)labels.Children.Add(new TextBlock{Text=item.Title=="Прозрачность (стекло)"?GlassHint():item.Description,Margin=new Thickness(0,4,0,0),Style=(Style)win.FindResource("hint")});
  if(item.Run==AccessDialog)((TextBlock)labels.Children[1]).Text="Правила TUN для отдельных приложений · "+ActiveRoute.entries.Count(r=>r.kind=="app");
  if(item.Group==1){
   var hint=(TextBlock)labels.Children[1];
   if(Net.AutoNetwork){
    var plan=CurrentPlan;
    if(item.Title=="Автоопределение сети"){
     hint.Text=plan==null?"Выбор режима перед подключением. LAN выключен.":plan.Summary;
     hint.TextWrapping=TextWrapping.Wrap;hint.TextTrimming=TextTrimming.None;
    }
    if(item.Title=="TUN-режим"||item.Title=="Системный прокси"||item.Title=="Разрешить LAN"){
     var switcher=line.Children.OfType<CheckBox>().Single();
     bool proxy=plan!=null&&plan.useProxy;
     switcher.IsChecked=item.Title=="TUN-режим"?!proxy:item.Title=="Системный прокси"&&proxy;
     line.IsEnabled=false;line.Opacity=.7;line.ToolTip="Для ручного выбора отключите автоопределение сети.";
     if(item.Title=="Разрешить LAN")hint.Text="Автоматический режим не открывает прокси другим устройствам.";
    }
   }
   if(item.Editor!=null)hint.Text="Адрес сервера · "+String.Join(" → ",ResolverOrder().Select(i=>resolverNames[i]));
   if(item.Caption==ProxyAddress&&Net.Lan){
    var hosts=LanAddresses().Select(a=>a+":"+MixedPort).ToArray();
    hint.Text=hosts.Length==0?"Нет частного IPv4 с установленным шлюзом.":"LAN · "+String.Join(", ",hosts);
   }
   if(item.Title=="Разрешить LAN"&&Net.Kill){line.IsEnabled=false;hint.Text="Сначала выключите Kill Switch.";}
   if((running||stopping)&&item.Run==null&&item.Title!="Автообновление пинга"&&item.Title!="Увеличенное время ожидания"&&item.Title!="Запоминать порядок серверов"&&item.Title!="Всегда запускать от администратора"){
    line.IsEnabled=false;line.Opacity=.65;line.ToolTip="Для изменения отключите VPN.";
   }
  }
  line.Children.Add(labels);
  return new Border{Child=line,CornerRadius=new CornerRadius(15),Background=optionFill,BorderBrush=ColorOf("#302A43"),BorderThickness=new Thickness(1),Margin=new Thickness(0,0,0,9),Padding=new Thickness(17,11,20,11)};
 }
 static void ShowOptions(){
  string term=query.Text.Trim();
  if(Find<Grid>("Preferences").IsVisible)
   info.Text=(running||stopping)&&(category==1||category==allTabs||term.Length>0)?"Чтобы изменить сетевой режим, отключите VPN.":"Изменения сохраняются автоматически на этом компьютере.";
  bool filter=term.Length>0;
  Find<TextBlock>("QueryHint").Visibility=query.Text.Length==0?Visibility.Visible:Visibility.Collapsed;
  Find<Button>("ClearQuery").Visibility=query.Text.Length>0?Visibility.Visible:Visibility.Collapsed;
  for(int i=0;i<categories.Count;i++){
   bool chosen=i==(filter?allTabs:category);
   categories[i].Background=chosen?(Brush)win.FindResource("Accent"):ColorOf("#211E31");
   categories[i].Foreground=ColorOf(chosen?"#211437":"#CDC4E4");
  }
  optionsPanel.Children.Clear();
  int previous=-1;
  foreach(var item in options){
   if(filter){
    var full=tabs[item.Group]+" "+item.Title+" "+item.Description;
    if(full.IndexOf(term,StringComparison.OrdinalIgnoreCase)<0)continue;
   }else if(category!=allTabs&&item.Group!=category)continue;
   if((filter||category==allTabs)&&previous!=item.Group){
    optionsPanel.Children.Add(new TextBlock{Text=tabs[item.Group],Margin=new Thickness(2,previous<0?0:10,0,9),FontSize=14,FontWeight=FontWeights.Bold,Foreground=ColorOf("#C5AEFF")});
   }
   previous=item.Group;optionsPanel.Children.Add(OptionRow(item));
  }
  if(previous<0)optionsPanel.Children.Add(new TextBlock{Text="Ничего не найдено. Попробуйте другое слово.",Margin=new Thickness(0,40,0,0),HorizontalAlignment=HorizontalAlignment.Center,Foreground=ColorOf("#B6ACC9")});
  Find<ScrollViewer>("SettingsScroll").ScrollToTop();
 }
 static void InitPreferences(){
  if(!testing&&File.Exists(settingsFile)){
   try{prefs=json.Deserialize<Preferences>(File.ReadAllText(settingsFile))??new Preferences();}
   catch(Exception e){Failure("Чтение настроек",e);}
  }
  if(prefs.Network==null)prefs.Network=new NetworkOptions();
  if(!testing&&!File.Exists(settingsFile)&&!File.Exists(file)&&!File.Exists(collectionFile))Net.AutoNetwork=true;
  InitRouting();
  Net.Normalize();
  descending=prefs.RememberOrder&&prefs.Reverse;
  query=Find<TextBox>("Query");optionsPanel=Find<StackPanel>("Options");
  for(int i=0;i<tabs.Length;i++){
   int idx=i;
   var content=new StackPanel{Orientation=Orientation.Horizontal};
   content.Children.Add(Glyph(tabIcons[i],14));
   content.Children.Add(new TextBlock{Text=tabs[i],Margin=new Thickness(8,0,0,0),VerticalAlignment=VerticalAlignment.Center});
   var b=new Button{Content=content,Height=37,FontSize=13,Margin=new Thickness(0,0,7,8)};
   AutomationProperties.SetName(b,tabs[i]);
   b.Click+=(s,e)=>{category=idx;query.Clear();ShowOptions();if(idx==1||idx==allTabs)PreviewNetwork();};
   categories.Add(b);Find<WrapPanel>("Categories").Children.Add(b);
  }
  AppearanceOptions();
  Option(0,"\uE790","Фон подключения","Показывать снег и световые волны вокруг кнопки подключения.",()=>prefs.Art,v=>prefs.Art=v);
  Option(0,"\uE7C1","Флаги стран","Показывать флаги в списке серверов и на карточке подключения.",()=>prefs.Flags,v=>prefs.Flags=v);
  Option(0,"\uE8FD","Компактный список","Скрыть протокол в списке, чтобы видеть больше серверов.",()=>prefs.Compact,v=>prefs.Compact=v);
  Option(0,"\uE701","Индикатор пинга","Показывать деления рядом со временем ответа в миллисекундах.",()=>prefs.Bars,v=>prefs.Bars=v);
  NetworkSettings();
  Option(1,"\uE823","Увеличенное время ожидания","Ждать ответ при замере пинга до 3 секунд вместо 1,5 секунды.",()=>prefs.LongTimeout,v=>prefs.LongTimeout=v);
  Option(1,"\uE8CB","Запоминать порядок серверов","Сохранять выбранное направление сортировки по пингу между запусками.",()=>prefs.RememberOrder,v=>{prefs.RememberOrder=v;prefs.Reverse=descending;});
  Option(1,"\uE72C","Автообновление пинга","Измерять задержку при загрузке серверов и затем каждую минуту.",()=>prefs.AutoPing,v=>prefs.AutoPing=v);
  ActionRow(1,"\uE8C7","Активная подписка","Загрузить список серверов и срок действия. Провайдер получит HWID для своего домена.","Обновить",()=>{
   if(links.Count==0){info.Text="Сначала добавьте HTTPS-подписку.";return;}
   SetScreen(false);RefreshCurrent();
  });
  BehaviorSettings();
  Option(2,"\uEA8F","Уведомление о сворачивании","Показывать уведомление при первом сворачивании в трей после запуска.",()=>prefs.Notify,v=>{prefs.Notify=v;notified=false;});
  Option(2,"\uE769","Приостанавливать пинг в трее","Пропускать автоматические замеры, пока окно скрыто в трее.",()=>prefs.PauseHidden,v=>prefs.PauseHidden=v);
  updateSetting=new Setting{Group=3,Icon="\uE7B8",Title="Gudini v"+CurrentBuild,
   Description="",Caption="Проверить",Run=ManualUpdate};
  options.Add(updateSetting);
  Find<Button>("UpdateLater").Click+=(s,e)=>DismissUpdate();
  Find<Button>("InstallUpdate").Click+=(s,e)=>DownloadUpdate();
  MiscOptions();
  query.TextChanged+=(s,e)=>ShowOptions();
  Find<Button>("ClearQuery").Click+=(s,e)=>{query.Clear();query.Focus();};
  Find<Button>("Settings").Click+=(s,e)=>SetScreen(true);

  win.PreviewKeyDown+=(s,e)=>{
   if(ruleDialog!=null){if(e.Key==Key.Escape){e.Handled=true;ruleDialog.Back();}return;}
   if(appPicker!=null){
    if(e.Key==Key.Escape){e.Handled=true;appPicker.Close();}
    else if(e.Key==Key.F&&Keyboard.Modifiers==ModifierKeys.Control){e.Handled=true;appPicker.Search.Focus();}
    return;
   }
   if(updatePanel!=null){if(e.Key==Key.Escape){e.Handled=true;DismissUpdate();}return;}
   if(diagnosis!=null){if(e.Key==Key.Escape){e.Handled=true;diagnosis.Dismiss();}return;}
   if(RoutingVisible&&e.Key==Key.Escape){LeaveRuleEditor();e.Handled=true;return;}
   if(Find<Grid>("Preferences").Visibility!=Visibility.Visible)return;
   if(e.Key==Key.Escape){if(query.Text.Length>0)query.Clear();else SetScreen(false);e.Handled=true;}
   if(e.Key==Key.F&&Keyboard.Modifiers==ModifierKeys.Control){query.Focus();query.SelectAll();e.Handled=true;}
  };
  SetupFrame();ApplySettings();
 }
 static void TestPreferences(){
  TestRouting();
  var back=Find<Button>("Back");var settings=Find<Button>("Settings");var subs=Find<Button>("Subscriptions");
  settings.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));win.UpdateLayout();
  Require(back.IsVisible&&subs.IsVisible&&!settings.IsVisible,"settings navigation");
  var shot=new RenderTargetBitmap((int)win.ActualWidth,(int)win.ActualHeight,96,96,PixelFormats.Pbgra32);
  shot.Render(win);var png=new PngBitmapEncoder();png.Frames.Add(BitmapFrame.Create(shot));
  using(var f=File.Create("settings.png"))png.Save(f);
  Require(categories.Count==tabs.Length&&optionsPanel.Children.Count==options.Count(item=>item.Group==0),"settings tabs");
  query.Text="трей";Require(optionsPanel.Children.Count>=2,"settings search");
  query.Clear();
  for(int i=0;i<tabs.Length;i++){categories[i].RaiseEvent(new RoutedEventArgs(Button.ClickEvent));win.UpdateLayout();Require(optionsPanel.Children.Count>0,"empty category");}
  categories[3].RaiseEvent(new RoutedEventArgs(Button.ClickEvent));win.UpdateLayout();
  Require(optionsPanel.Children.Count==1,"updates card");
  RenderExample("updates.png");
  var card=(DockPanel)((Border)optionsPanel.Children[0]).Child;
  var check=card.Children.OfType<Button>().Single();
  Require((string)check.Content=="Проверить","updates button");
  TestUpdates(check);
  TestMisc();
  TestBehavior();
  TestNetwork();
  TestAppearance();
  prefs.Art=false;prefs.Flags=false;prefs.Compact=true;ApplySettings();
  Require(Find<Viewbox>("Art").Visibility==Visibility.Collapsed&&all[0].FlagWidth.Value==0&&all[0].DetailVisible==Visibility.Collapsed,"appearance");
  var sample=Path.Combine(Path.GetTempPath(),Guid.NewGuid().ToString("N")+".json");
  try{
   WritePreferences(sample);prefs.ToTray=false;WritePreferences(sample);
   var restored=json.Deserialize<Preferences>(File.ReadAllText(sample));
   Require(restored.Compact&&!restored.Flags&&!restored.ToTray&&restored.AutoPing,"preferences persistence");
  }finally{File.Delete(sample);}
  prefs=new Preferences();ApplySettings();
  subs.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(Find<Grid>("Manage").IsVisible&&back.IsVisible&&settings.IsVisible&&!subs.IsVisible,"settings to subscriptions");
  settings.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(Find<Grid>("Preferences").IsVisible&&back.IsVisible,"subscriptions to settings");
  back.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(Find<Grid>("Home").IsVisible&&settings.IsVisible&&subs.IsVisible&&!back.IsVisible,"back to servers");
  subs.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  back.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(Find<Grid>("Home").IsVisible&&!back.IsVisible,"subscriptions to servers");
 }
}
