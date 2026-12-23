using System;
using System.Collections.Generic;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Media;
using System.Web;

partial class Gudini {
 static readonly HashSet<string> folded=new HashSet<string>(),searchFolded=new HashSet<string>();
 static ScrollViewer cardView;
 static StackPanel groups;
 static Button layoutMode;
 static string FavoriteKey(Uri u){
  var q=HttpUtility.ParseQueryString(u.Query);
  string value=String.Join("|",u.Authority,q["type"]??"tcp",q["security"]??"none",q["sni"],q["host"],q["path"],q["serviceName"],u.Fragment);
  if(u.Scheme!="vless")value=u.Scheme+"|"+value;
  using(var sha=SHA256.Create())return Convert.ToBase64String(sha.ComputeHash(Encoding.UTF8.GetBytes(value)));
 }
 static string CountryName(string code){
  if(code=="*")return "Избранные";
  string name;
  return code!="XX"&&countryNames.TryGetValue(code,out name)?name:"Другие серверы";
 }
 static void InitCardView(){
  cardView=Find<ScrollViewer>("CardView");groups=Find<StackPanel>("Groups");
  layoutMode=Find<Button>("LayoutMode");
  layoutMode.Click+=(s,e)=>{prefs.Cards=!prefs.Cards;SaveSettings();RenderRows();};
  search.TextChanged+=(s,e)=>{searchFolded.Clear();cardView.ScrollToTop();};
 }
 static Profile CurrentProfile(){
  return library.active>=0&&library.active<library.items.Count?library.items[library.active]:null;
 }
 static void ToggleFavorite(Node node){
  var p=CurrentProfile();
  if(p==null||node.FavoriteId==""||busy)return;
  var before=p.favorites??new List<string>();
  var set=new HashSet<string>(before);
  if(!set.Remove(node.FavoriteId)){set.Add(node.FavoriteId);folded.Remove("*");}
  else folded.Remove(node.Region);
  p.favorites=set.ToList();
  try{Persist(library);}
  catch(Exception e){p.favorites=before;Failure("Избранное",e);info.Text="Не удалось сохранить избранное.";return;}
  RenderGroups(rows.Items.Cast<Node>().ToList());
 }
 static Button FlatButton(object content,string hint){
  var b=new Button{Content=content,ToolTip=hint,Height=Double.NaN,HorizontalContentAlignment=HorizontalAlignment.Stretch,VerticalContentAlignment=VerticalAlignment.Stretch};
  b.Template=(ControlTemplate)win.FindResource("FlatCard");
  AutomationProperties.SetName(b,hint);return b;
 }
 static TextBlock CardText(string text,double size,string tone,FontWeight weight){
  return new TextBlock{Text=text,FontSize=size,Foreground=ColorOf(tone),FontWeight=weight,TextTrimming=TextTrimming.CharacterEllipsis,VerticalAlignment=VerticalAlignment.Center};
 }
 static Border Tile(Node node,bool favorite,int col){
  bool active=direct==null?selected==node.Index:node.Index==0;
  var bg=ColorOf(active?"#30234D":"#191726");
  var edge=ColorOf(active?"#AA87FF":"#302A43");
  var frame=new Border{Margin=new Thickness(col==0?0:5,0,col==0?5:0,8),BorderBrush=edge,BorderThickness=new Thickness(active?2:1),Background=bg,Height=prefs.Compact?54:63,CornerRadius=new CornerRadius(16),DataContext=node};
  frame.MouseEnter+=(s,e)=>{if(!active){frame.Background=ColorOf("#242039");frame.BorderBrush=ColorOf("#7059A2");}};
  frame.MouseLeave+=(s,e)=>{frame.Background=bg;frame.BorderBrush=edge;};
  var line=new DockPanel();frame.Child=line;
  var star=Glyph(favorite?"\uE735":"\uE734",17);
  star.Foreground=ColorOf(favorite?"#C4ABFF":"#A49DBB");
  var save=FlatButton(star,favorite?"Убрать из избранного":"Добавить в избранное");
  save.Width=36;save.Margin=new Thickness(0,0,3,0);
  save.MouseEnter+=(s,e)=>star.Foreground=ColorOf("#F6F4FF");
  save.MouseLeave+=(s,e)=>star.Foreground=ColorOf(favorite?"#C4ABFF":"#A49DBB");
  save.Click+=(s,e)=>ToggleFavorite(node);
  DockPanel.SetDock(save,Dock.Right);line.Children.Add(save);
  var body=new DockPanel{Margin=new Thickness(active?11:12,0,0,0)};
  if(prefs.Flags){
   var flag=new Border{Background=node.Flag,Width=32,Height=23,CornerRadius=new CornerRadius(5),Margin=new Thickness(0,0,10,0),VerticalAlignment=VerticalAlignment.Center};
   DockPanel.SetDock(flag,Dock.Left);body.Children.Add(flag);
  }
  var ping=CardText("",12,"#D6BEFF",FontWeights.SemiBold);
  ping.SetBinding(FrameworkElement.ToolTipProperty,new Binding("PingHint"));
  ping.SetBinding(TextBlock.TextProperty,new Binding("CardPing"));
  ping.SetBinding(TextBlock.ForegroundProperty,new Binding("Tint"));
  ping.Margin=new Thickness(5,0,0,0);
  DockPanel.SetDock(ping,Dock.Right);body.Children.Add(ping);
  var labels=new StackPanel{VerticalAlignment=VerticalAlignment.Center};
  labels.Children.Add(CardText(node.Name,14,"#F5F2FF",FontWeights.Bold));
  if(!prefs.Compact){
   var sub=CardText(node.Protocol,11.5,"#A29BB8",FontWeights.Medium);
   sub.Margin=new Thickness(0,3,0,0);labels.Children.Add(sub);
  }
  body.Children.Add(labels);
  var choose=FlatButton(body,node.Name+Environment.NewLine+node.Detail);
  choose.Click+=(s,e)=>{if(rows.Items.Contains(node))rows.SelectedItem=node;};
  line.Children.Add(choose);return frame;
 }
 static Button GroupBar(string key,List<Node> nodes,UniformGrid grid){
  bool favorite=key=="*";
  var header=new DockPanel{Margin=new Thickness(3,0,3,0)};
  var arrow=Glyph("\uE70D",11);arrow.Foreground=ColorOf("#A49DBB");arrow.Margin=new Thickness(11,0,2,0);
  DockPanel.SetDock(arrow,Dock.Right);header.Children.Add(arrow);
  int best=nodes.Where(n=>n.Delay>=0).Select(n=>n.Delay).DefaultIfEmpty(-1).Min();
  if(best>=0){
   var latency=CardText(best==0?"<1 мс":"от "+best+" мс",11.5,"#C5AEFF",FontWeights.SemiBold);
   DockPanel.SetDock(latency,Dock.Right);header.Children.Add(latency);
  }
  if(favorite){
   var star=Glyph("\uE735",14);star.Foreground=ColorOf("#C4ABFF");star.Margin=new Thickness(0,0,8,0);header.Children.Add(star);
  }else if(prefs.Flags&&key!="XX")header.Children.Add(new Border{Width=21,Height=14,VerticalAlignment=VerticalAlignment.Center,CornerRadius=new CornerRadius(3),Margin=new Thickness(0,0,9,0),Background=nodes[0].Flag});
  var title=CardText(CountryName(key).ToUpperInvariant(),12,favorite?"#D6BEFF":"#E9E3FA",FontWeights.Bold);
  title.MaxWidth=230;header.Children.Add(title);
  var count=CardText(nodes.Count.ToString(),12,"#A49DBB",FontWeights.SemiBold);count.Margin=new Thickness(9,0,0,0);header.Children.Add(count);
  header.Children.Add(new Border{Height=1,VerticalAlignment=VerticalAlignment.Center,Background=ColorOf("#38304C"),Margin=new Thickness(12,0,12,0)});
  var b=FlatButton(header,"Свернуть или развернуть · "+CountryName(key));b.Height=33;b.Margin=new Thickness(0,0,0,3);
  Action<bool> expand=value=>{grid.Visibility=value?Visibility.Visible:Visibility.Collapsed;arrow.Text=value?"\uE70D":"\uE76C";};
  var collapsed=search.Text.Trim().Length==0?folded:searchFolded;
  expand(!collapsed.Contains(key));
  b.Click+=(s,e)=>{if(!collapsed.Remove(key))collapsed.Add(key);expand(!collapsed.Contains(key));};
  return b;
 }
 static void RenderGroups(List<Node> list){
  rows.Visibility=prefs.Cards?Visibility.Collapsed:Visibility.Visible;
  cardView.Visibility=prefs.Cards?Visibility.Visible:Visibility.Collapsed;
  FitDashboard();
  Find<TextBlock>("LayoutIcon").Text=prefs.Cards?"\uE8FD":"\uECA5";
  layoutMode.ToolTip=prefs.Cards?"Показать списком":"Показать карточки по странам";
  AutomationProperties.SetName(layoutMode,layoutMode.ToolTip.ToString());
  groups.Children.Clear();
  if(!prefs.Cards)return;
  var p=CurrentProfile();
  var favorites=new HashSet<string>(p==null||p.favorites==null?new List<string>():p.favorites);
  var buckets=list.GroupBy(n=>favorites.Contains(n.FavoriteId)?"*":n.Region)
    .OrderBy(g=>g.Key=="*"?0:g.Key=="XX"?2:1).ThenBy(g=>CountryName(g.Key),StringComparer.CurrentCultureIgnoreCase);
  foreach(var bucket in buckets){
   var grid=new UniformGrid{Columns=2};
   var items=bucket.ToList();
   groups.Children.Add(GroupBar(bucket.Key,items,grid));
   for(int i=0;i<items.Count;i++)grid.Children.Add(Tile(items[i],bucket.Key=="*",i%2));
   groups.Children.Add(grid);
  }
 }

 static void TestCards(){
  var original=library;
  var list=new List<string>();
  string[] names={"🇸🇪 Стокгольм","🇹🇷 Стамбул","🇩🇪 Франкфурт","🇩🇪 Берлин","🇵🇱 Варшава","🇵🇱 Краков","🇳🇱 Амстердам","🇳🇱 Роттердам","🇯🇵 Токио","🇯🇵 Осака"};
  int[] delay={45,72,48,53,36,49,56,62,185,203};
  for(int i=0;i<names.Length;i++)list.Add("vless://11111111-2222-4444-8888-555555555555@node"+i+".example.org:443?security=tls&type="+new[]{"tcp","grpc","xhttp","ws"}[i%4]+"#"+Uri.EscapeDataString(names[i]));
  var p=new Profile{input="https://example.org/cards",list=list,index=0};
  library=new Library{active=0,items=new List<Profile>{p}};
  LoadActive();
  layoutMode.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(prefs.Cards&&groups.Children.Count==12,"groups");
  for(int i=0;i<all.Count;i++)all[i].Set(delay[i]);
  ToggleFavorite(all[0]);ToggleFavorite(all[1]);
  RenderRows();win.UpdateLayout();
  var grid=(UniformGrid)groups.Children[1];
  Require(grid.Columns==2&&grid.Children.Count==2&&p.favorites.Count==2,"favorites");
  Require(DeserializeProfiles(storeJson.Serialize(library)).items[0].favorites.Count==2,"favorite storage");
  Details();last.Text="Пример списка   ·   Тестовые значения пинга";win.UpdateLayout();
  RenderExample("server-cards.png");
  TestDashboardSizes();
  var fold=(Button)groups.Children[0];
  fold.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(grid.Visibility==Visibility.Collapsed,"collapse");
  fold.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  var line=(DockPanel)((Border)grid.Children[1]).Child;
  ((Button)line.Children[1]).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(selected==1,"card selection");
  ((Button)line.Children[0]).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(p.favorites.Count==1&&selected==1,"unfavorite");
  search.Text="Германия";Require(rows.Items.Count==2,"country search");
  layoutMode.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(!prefs.Cards&&rows.Visibility==Visibility.Visible,"list");
  library=original;LoadActive();search.Text="Германия";
 }
}

