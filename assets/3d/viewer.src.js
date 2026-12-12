import * as T from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
export function studio(canvas,root,range) {
 const scene=new T.Scene(),cam=new T.PerspectiveCamera(32,1,.1,40);
 const renderer=new T.WebGLRenderer({canvas,alpha:true,antialias:true});
 renderer.setPixelRatio(Math.min(devicePixelRatio,2));
 cam.position.z=8.6;
 scene.add(new T.HemisphereLight(0xffffff,0x839ac9,2));
 for(const [x,y,z] of [[4,6,3],[-5,1,-3],[0,3,-6]]){
  const light=new T.DirectionalLight(0xfff5ef,3);light.position.set(x,y,z);scene.add(light);
 }
 let model,request=0,angle=-24,drag,frame,visible=false;
 const loader=new GLTFLoader(), textures=new T.TextureLoader();
 const motion=matchMedia('(prefers-reduced-motion: reduce)');
 function draw(t){
  if(!visible||!model)return;
  const drift=motion.matches||drag?0:Math.sin(t/1100);
  model.rotation.set(.07+drift*.025,angle*Math.PI/180,-.045,'YXZ');
  model.position.y=.047*drift;
  renderer.render(scene,cam);
 }
 function animate(t){draw(t);if(visible&&!motion.matches)frame=requestAnimationFrame(animate)}
 function resume(){cancelAnimationFrame(frame);animate(performance.now())}
 motion.addEventListener('change',resume);
 new IntersectionObserver(([e])=>{visible=e.isIntersecting;resume()}).observe(canvas);
 new ResizeObserver(()=>{
  const w=canvas.clientWidth,h=canvas.clientHeight;if(!w||!h)return;
  renderer.setSize(w,h,false);cam.aspect=w/h;cam.position.z=Math.max(8.6,5.5/cam.aspect);cam.updateProjectionMatrix();resume();
 }).observe(canvas);
 function rotate(value){angle=((value+540)%360+360)%360-180;range.value=Math.round(angle);draw(performance.now())}
 range.oninput=()=>rotate(+range.value);
 canvas.onpointerdown=e=>{canvas.setPointerCapture(e.pointerId);drag=[e.clientX,angle]};
 canvas.onpointermove=e=>{if(drag)rotate(drag[1]+(e.clientX-drag[0])*1.1)};
 canvas.onlostpointercapture=()=>{drag=null};
 function dispose(obj){
  obj?.traverse(o=>{o.geometry?.dispose();o.material?.map?.dispose();o.material?.dispose()});
 }
 return async (key,src)=>{
  const id=++request;
  const [{scene:next},map]=await Promise.all([loader.loadAsync(new URL('3d/'+key+'.glb',root).href),textures.loadAsync(src)]);
  if(request!==id){dispose(next);map.dispose();return}
  map.colorSpace=T.SRGBColorSpace;map.flipY=false;map.anisotropy=4;
  next.traverse(o=>{if(o.material?.name.startsWith('Skin_'))o.material=new T.MeshBasicMaterial({map,alphaTest:.45})});
  if(model){scene.remove(model);dispose(model)}
  scene.add(model=next);canvas.dataset.model=key;resume();
 };
}
