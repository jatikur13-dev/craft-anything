// Game component inventory, counts only.
//@category GameFormat
import ghidra.app.util.headless.HeadlessScript;
import ghidra.program.model.listing.Function;
import ghidra.program.model.address.Address;
import java.util.regex.Pattern;
import ghidra.program.model.mem.MemoryBlock;
import java.util.*;
import ghidra.program.model.pcode.PcodeOp;
public class GameFormat extends HeadlessScript {
    // Export counts only. No linkage addresses, target strings, symbols or bodies leave Ghidra.
    private static final String[][] TOPICS = {
        {"render", "d3d12|dxgi|direct3d|renderpass|drawcall|rendergraph|commandqueue|swapchain"},
        {"shading", "shader|shadowmap|pipelinestate|postprocess|ambientocclusion|tonemap|gbuffer"},
        {"scaling", "dlss|nvsdkngx|fsr[23]|xess|frameinterpolation|opticalflow|upscal"},
        {"stream", "streaming|streamasset|loadasset|texturepool|resourcecache|psarc|dstorage|directstorage|texturestream"},
        {"jobs", "workerthread|threadpool|jobsystem|jobqueue|dispatchjob|workerqueue|taskgraph|jobmanager"},
        {"clock", "deltatime|gametime|frametime|timestep|timescale|framelimit|tickrate|simulationtime"},
        {"control", "gamepad|xinput|inputaction|inputmap|inputdevice|controllerinput|keybind|dualshock|dualsense"},
        {"pose", "skeleton|skeletal|skinning|boneindex|bindpose|jointmatrix|jointtransform|bonematrix"},
        {"animation", "animation|animclip|animstate|animgraph|animator|motionmatching|animblend|blendtree|morphtarget"},
        {"motion", "rootmotion|footplant|footik|inversekinematic|locomotion|motionwarp|stridewarp|footstep|ragdoll"},
        {"physics", "physics|collider|collision|rigidbody|raycast|broadphase|havok|physx|hitbox"},
        {"combat", "parry|dodge|stagger|stancemanager|swordattack|combatsystem|perfectblock|attackstate|counterattack|melee|blockbreak"},
        {"camera", "camerashake|cameracontroller|fieldofview|depthoffield|motionblur|cameraposition|cameramode"},
        {"audio", "soundbank|audiomixer|audioengine|wwise|xaudio|fmod|soundengine|audiodevice"}
    };

    // Only aggregate, allowlisted concepts leave the process. No target text, disassembly or addresses.
    // Keep the same exclusions for progress and mission tags (permissionState, requestId, ...).
    private static final String MISSION = "(?:(?<!sub)(?<!trans)(?<!per)(?<!com)(?<!ad)mission|(?<!re)quest)";
    private static final String[][] DETAILS = {
        {"hitbox","hitbox|hurtbox|hitvolume|damagevolume|attackvolume|meleetrace|weapontrace|swordtrace"},
        {"shape","capsule|spherecast|spheretrace|boxtrace|collisionradius|hitextent|collisionvolume|collisionbox|sweepsphere"},
        {"damage","damage|healthloss|hitpointloss|dmgmult"},
        {"factor","damagemult|damagescale|damageratio|damagefactor|damagebonus|damagereduction|damageamount|basedamage|criticaldamage"},
        {"health","health|hitpoints|currenthp|maxhp"},
        {"parry","parry|parries|parried|perfectblock|perfectdeflect"},
        {"perfect","perfectparry|perfectblock|perfectdeflect"},
        {"window","parry(window|time|duration|delay|grace|start|end|frame|threshold|interval)|(?:window|time|duration|delay|grace|start|end|frame|threshold|interval)(?:perfect)?parry|perfectblockwindow|deflectwindow"},
        {"event","animevent|animationevent|animnotify|animationnotify|animmarker|animationmarker|attackevent|hitevent|hitframe|activeframe"},
        {"weapon","sword|katana|melee|weaponattack"},
        {"strike","attack|strike|counterhit"},
        {"quest",MISSION+"(?:state|start|end|id|data|manager|objective|complete)|mainquest|sidequest|storyquest"},
        {"dialogue","dialogue|voiceline|conversation|speechline"},
        {"scene","cutscene|cinematic|storyboard|moviesequence"},
        {"progress",MISSION+"(?:progress|state)|checkpoint|savegame|storyprogress"},
        {"chapter","prologue|epilogue|chapter(?:id|number|start|end|[0-9])|storyact|storychapter"},
        {"cast","charactername|speakerid|npcname|dialoguespeaker|(?<!re)questgiver|companionid"},
        {"subtitle","subtitle|closedcaption|captiontrack"}
    };
    private static final String[] FOCUS={"combat","animation","hitbox","shape","damage","factor","health","parry","perfect","window","event","weapon","strike","physics","clock",
        "quest","dialogue","scene","progress","chapter","cast","subtitle"};
    private static final String[][] PAIRS={
        {"combat","animation"},{"strike","animation"},{"weapon","animation"},{"event","combat"},
        {"hitbox","animation"},{"hitbox","shape"},{"hitbox","damage"},{"physics","combat"},
        {"damage","health"},{"damage","factor"},{"damage","combat"},{"parry","animation"},
        {"parry","clock"},{"parry","window"},{"parry","combat"},{"parry","damage"},
        {"quest","progress"},{"quest","dialogue"},{"quest","scene"},
        {"dialogue","scene"},{"dialogue","cast"},{"scene","subtitle"}
    };
    private boolean mechanics;
    private final Map<String,Set<Long>> params = new TreeMap<>();
    private final Set<Address> formulas = new HashSet<>();
    private static final Pattern NUMERIC = Pattern.compile(
        "(?i)^(parrywindowms|perfectparrywindowms|parrywindowframes|perfectparrywindowframes|hitboxradiuscm|hitboxheightcm|hitboxwidthcm|basedamage|damagemultiplier)[:=]([0-9]{1,5}(?:\\.[0-9]{1,3})?)$");
    private void parameter(Address addr,String label) {
        var match=NUMERIC.matcher(label);
        if(match.matches()){
            // Preserve at most the first 16 different values per parameter, in thousandths.
            var set=params.computeIfAbsent(match.group(1).toLowerCase(Locale.ROOT), k -> new TreeSet<>());
            if(set.size()<16) set.add(new java.math.BigDecimal(match.group(2)).movePointRight(3).longValueExact());
        }
        if("damage=basedamage*damagemultiplier".equalsIgnoreCase(label)) formulas.add(addr);
    }

    private final Map<Function,Set<Function>> incoming=new HashMap<>(),outgoing=new HashMap<>();
    private Set<Function> neighbours(Set<Function> fs, boolean up) throws Exception {
        Set<Function> out=new HashSet<>();
        var cache=up?incoming:outgoing;
        for(var f:fs){
            monitor.checkCancelled();
            if(!cache.containsKey(f)){
                var ns=up?f.getCallingFunctions(monitor):f.getCalledFunctions(monitor);
                var local=new HashSet<Function>();
                for(var n:ns) if(!n.isExternal() && !n.equals(f)) local.add(n);
                cache.put(f,local);
            }
            out.addAll(cache.get(f));
        }
        return out;
    }
    private static <T> int common(Set<T> a, Set<T> b) {
        var s=new HashSet<T>(a);
        s.retainAll(b);
        return s.size();
    }
    private final Map<String,Map<Address,Integer>> nextCalls=new HashMap<>();
    private void siteContext(String name,Topic t) throws Exception {
        Map<Address,Integer> calls=new HashMap<>();
        nextCalls.put(name,calls);
        int visited=0,found=0;
        for(Address src:new TreeSet<>(t.code)){
            if(visited==4096) break;
            visited++;
            monitor.checkCancelled();
            var ins=currentProgram.getListing().getInstructionAt(src);
            var fn=currentProgram.getFunctionManager().getFunctionContaining(src);
            // Only the next direct call within eight fall-through instructions, never across a branch.
            for(int n=0;n<8 && ins!=null && fn!=null;n++){
                if(ins.getFlowType().isJump() || ins.getFlowType().isCall() || ins.getFallThrough()==null) break;
                ins=currentProgram.getListing().getInstructionAt(ins.getFallThrough());
                if(ins==null || !fn.getBody().contains(ins.getAddress())) break;
                if(ins.getFlowType().isCall()){
                    Address[] dst=ins.getFlows();
                    if(dst.length==1 && !ins.getFlowType().isComputed()){
                        calls.merge(dst[0],1,Integer::sum);
                        found++;
                    }
                    break;
                }
            }
        }
        int max=Collections.max(calls.isEmpty()?List.of(0):calls.values());
        println("GAMEINFO focus_"+name+"="+t.labels+","+t.code.size()+","+t.direct.size()+","+visited+","+found+","+max);
    }
    private void pair(String left,String right) throws Exception {
        var a=topics.get(left);
        var b=topics.get(right);
        Set<Function> x=new HashSet<>(a.direct), y=new HashSet<>(b.direct);
        x.removeAll(b.direct); y.removeAll(a.direct);
        var xc=neighbours(x,true); var yc=neighbours(y,true);
        var xd=neighbours(x,false); var yd=neighbours(y,false);
        int ab=common(x,yc),ba=common(y,xc);
        for(var s:List.of(xc,yc,xd,yd)){
            s.removeAll(a.direct); s.removeAll(b.direct);
        }
        println("GAMEINFO pair_"+left+"_"+right+"="+common(a.direct,b.direct)+","+common(a.code,b.code)+","+
            common(nextCalls.get(left).keySet(),nextCalls.get(right).keySet())+","+ab+","+ba+","+
            common(xd,yc)+","+common(yd,xc)+","+common(xc,yc)+","+common(xd,yd));
    }
    private static boolean op(ghidra.program.model.pcode.PcodeOp o,int... tags){
        if(o==null)return false;
        for(int tag:tags) if(o.getOpcode()==tag)return true;
        return false;
    }
    // High P-code def-use motifs only. A nearby multiply does not establish game semantics.
    private void flows() throws Exception {
        var decomp = new ghidra.app.decompiler.DecompInterface();
        var seen=new LinkedHashSet<Function>();
        var results=new HashMap<Function,Integer>();
        int candidates=0, large=0, attempted=0, ok=0;
        for(String name:List.of("window","hitbox","parry","factor","damage","event","combat","animation","shape","health")){
            var ordered=new ArrayList<>(topics.get(name).direct);
            ordered.sort(Comparator.comparing(f -> f.getEntryPoint()));
            seen.addAll(ordered);
        }
        candidates=seen.size();
        boolean ready=false;
        long end=System.nanoTime()+45_000_000_000L;
        try {
            decomp.toggleCCode(false);
            decomp.toggleSyntaxTree(true);
            ready=decomp.openProgram(currentProgram);
            for(var f:seen){
                monitor.checkCancelled();
                if(f.getBody().getNumAddresses()>32768){large++;continue;}
                if(!ready || attempted>=24 || System.nanoTime()>end) continue;
                attempted++;
                var result=decomp.decompileFunction(f,4,monitor);
                if(!result.decompileCompleted() || result.getHighFunction()==null) continue;
                ok++;
                int flags=0;
                var ops=result.getHighFunction().getPcodeOps();
                while(ops.hasNext()){
                    var action=ops.next();
                    if(action.getNumInputs()!=2)continue;
                    for(int i=0;i<2;i++){
                        var prev=action.getInput(i).getDef();
                        if(op(action,PcodeOp.INT_ADD,PcodeOp.INT_SUB,PcodeOp.FLOAT_ADD,PcodeOp.FLOAT_SUB)
                            && op(prev,PcodeOp.INT_MULT,PcodeOp.FLOAT_MULT)) flags|=1;
                        if(op(action,PcodeOp.INT_LESS,PcodeOp.INT_SLESS,PcodeOp.INT_LESSEQUAL,PcodeOp.INT_SLESSEQUAL,PcodeOp.FLOAT_LESS,PcodeOp.FLOAT_LESSEQUAL)
                            && op(prev,PcodeOp.INT_SUB,PcodeOp.FLOAT_SUB)) flags|=2;
                        if(op(action,PcodeOp.FLOAT_ADD) && op(prev,PcodeOp.FLOAT_MULT)
                            && op(action.getInput(1-i).getDef(),PcodeOp.FLOAT_MULT)) flags|=4;
                    }
                }
                results.put(f,flags);
            }
        } finally { decomp.dispose(); }
        println("GAMEINFO flow_scope="+candidates+","+large+","+attempted+","+ok);
        for(String name:List.of("damage","parry","hitbox","shape","animation","combat","window","factor")){
            int n=0,m=0,t=0,g=0;
            for(var f:topics.get(name).direct){
                Integer flags=results.get(f);
                if(flags==null) continue;
                n++;
                if((flags&1)!=0)m++;
                if((flags&2)!=0)t++;
                if((flags&4)!=0)g++;
            }
            println("GAMEINFO flow_"+name+"="+n+","+m+","+t+","+g);
        }
    }

    private static final String[] TRACE={"combat","animation","parry","window","perfect","hitbox","shape","damage","factor","health"};
    // Inspect a bounded local block even for huge functions that are unsuitable for SSA.
    // These measurements do not assign a nearby constant, call or data reference to an operand.
    private final Map<String,Set<Function>> slotReaders=new HashMap<>();
    private final Map<String,Set<Address>> tableSlots=new HashMap<>();
    private final Map<String,Set<Function>> handleReaders=new HashMap<>();
    private void pointerEvidence() throws Exception {
        var mem=currentProgram.getMemory();
        var tags=new HashMap<Long,Set<String>>();
        for(String name:TRACE){
            tableSlots.put(name,new HashSet<>());
            for(Address a:topics.get(name).observed) if(a.isMemoryAddress()){
                tags.computeIfAbsent(a.getOffset(), k -> new HashSet<>()).add(name);
            }
        }
        long total=0;
        if(currentProgram.getDefaultPointerSize()==8 && !currentProgram.getLanguage().isBigEndian()){
            for(MemoryBlock b:mem.getBlocks()){
                if(!b.isInitialized() || b.isExecute() || !Set.of(".rdata",".data").contains(b.getName()))continue;
                int n=(int)Math.min(b.getSize(),16L*1024*1024-total);
                if(n==0)break;
                byte[] bytes=new byte[n];
                n=b.getBytes(b.getStart(),bytes);
                total+=n;
                var buf=java.nio.ByteBuffer.wrap(bytes).order(java.nio.ByteOrder.LITTLE_ENDIAN);
                int first=(int)((-b.getStart().getOffset())&7);
                for(int i=first;i<=n-8;i+=8){
                    if((i&0xffff)==first)monitor.checkCancelled();
                    var matches=tags.get(buf.getLong(i));
                    if(matches==null)continue;
                    for(String name:matches){
                        var slots=tableSlots.get(name);
                        if(slots.size()<2048)slots.add(b.getStart().add(i));
                    }
                }
            }
        }
        println("GAMEINFO table_bytes="+total);
    }
    private Set<Function> consumers(Set<Address> slots,Set<Function> excluded) throws Exception {
        Set<Function> results=new HashSet<>();
        for(Address a:slots){
            monitor.checkCancelled();
            var refs=currentProgram.getReferenceManager().getReferencesTo(a);
            int visited=0;
            while(refs.hasNext() && visited++<512){
                var ref=refs.next();
                if(!ref.getReferenceType().isRead())continue;
                var src=ref.getFromAddress();
                var f=currentProgram.getFunctionManager().getFunctionContaining(src);
                if(f!=null && !f.isExternal() && !excluded.contains(f) && currentProgram.getListing().getInstructionAt(src)!=null) results.add(f);
            }
        }
        return results;
    }
    private void localTrace(String name) throws Exception {
        var t=topics.get(name);
        int checked=0,math=0,tests=0,branches=0,large=0;
        var nearbyWrites=new HashSet<Address>();
        for(Address src:new TreeSet<>(t.code)){
            if(checked==512)break;
            monitor.checkCancelled();
            var f=currentProgram.getFunctionManager().getFunctionContaining(src);
            if(f==null)continue;
            checked++;
            if(f.getBody().getNumAddresses()>32768)large++;
            boolean arith=false,cmp=false;
            var ins=currentProgram.getListing().getInstructionAt(src);
            for(int step=0;step<12 && ins!=null && f.getBody().contains(ins.getAddress());step++){
                var flow=ins.getFlowType();
                for(var op:ins.getPcode()){
                    if(op(op,PcodeOp.FLOAT_MULT,PcodeOp.FLOAT_DIV,PcodeOp.FLOAT_ADD,PcodeOp.FLOAT_SUB))arith=true;
                    if(op(op,PcodeOp.FLOAT_LESS,PcodeOp.FLOAT_LESSEQUAL,PcodeOp.INT_LESS,PcodeOp.INT_LESSEQUAL,PcodeOp.INT_SLESS,PcodeOp.INT_SLESSEQUAL))cmp=true;
                }
                if(flow.isConditional())branches++;
                if(flow.isJump() || flow.isCall() || ins.getFallThrough()==null)break;
                ins=currentProgram.getListing().getInstructionAt(ins.getFallThrough());
            }
            if(arith)math++;
            if(cmp)tests++;
            // Count nearby direct writes to writable data, including the first post-call stores.
            // Mere proximity is explicitly weaker than a data-flow edge.
            ins=currentProgram.getListing().getInstructionAt(src);
            int calls=0;
            for(int step=0;step<12 && ins!=null && f.getBody().contains(ins.getAddress());step++){
                for(var r:ins.getReferencesFrom()){
                    Address to=r.getToAddress();
                    if(!to.isMemoryAddress() || !r.getReferenceType().isWrite())continue;
                    var block=currentProgram.getMemory().getBlock(to);
                    if(block!=null && block.isWrite() && !block.isExecute())nearbyWrites.add(to);
                }
                if(ins.getFlowType().isCall() && ++calls>1)break;
                if(ins.getFlowType().isJump() || ins.getFallThrough()==null)break;
                ins=currentProgram.getListing().getInstructionAt(ins.getFallThrough());
            }
        }
        var slots=tableSlots.get(name);
        var readers=consumers(slots,Set.of());
        slotReaders.put(name,readers);
        var others=consumers(nearbyWrites,t.direct);
        handleReaders.put(name,others);
        println("GAMEINFO local_"+name+"="+checked+","+large+","+math+","+tests+","+branches+","+slots.size()+","+readers.size()+","+nearbyWrites.size()+","+others.size());
    }
    private void largeContext() throws Exception {
        var fns=new ArrayList<>(topics.get("parry").direct);
        fns.sort(Comparator.comparing(f -> f.getEntryPoint()));
        int count=0,insns=0,direct=0,indirect=0,cond=0,fp=0;
        Map<Address,Integer> frequencies=new HashMap<>();
        Set<Function> big=new HashSet<>();
        for(Function f:fns){
            if(f.getBody().getNumAddresses()<=32768 || insns>=150000)continue;
            big.add(f);
            count++;
            var it=currentProgram.getListing().getInstructions(f.getBody(),true);
            while(it.hasNext() && insns<150000){
                if((insns++&1023)==0)monitor.checkCancelled();
                var ins=it.next();
                var flow=ins.getFlowType();
                if(flow.isConditional())cond++;
                if(flow.isCall()){
                    var dst=ins.getFlows();
                    if(!flow.isComputed() && dst.length==1){direct++;frequencies.merge(dst[0],1,Integer::sum);}
                    else indirect++;
                }
                String mnemonic=ins.getMnemonicString().toUpperCase(Locale.ROOT);
                if(mnemonic.matches("V?(MUL|ADD|SUB|DIV|COMI|UCOMI)(SS|SD|PS|PD)"))fp++;
            }
        }
        int peak=frequencies.values().stream().max(Integer::compareTo).orElse(0);
        int touched=0;
        for(String name:FOCUS) if(common(big,topics.get(name).direct)>0)touched++;
        println("GAMEINFO registry="+count+","+insns+","+direct+","+indirect+","+frequencies.size()+","+peak+","+cond+","+fp+","+touched);
        for(String key:List.of("combat","animation","damage","shape","factor","health","parry")){
            var fs=topics.get(key).direct;
            int same=common(big,fs);
            var calls=nextCalls.get(key);
            var parry=nextCalls.get("parry").keySet();
            int together=0;
            for(var a:parry)together+=calls.getOrDefault(a,0);
            println("GAMEINFO cluster_"+key+"="+same+","+together);
        }
    }
    private void indirectReport() throws Exception {
        pointerEvidence();
        for(String name:TRACE)localTrace(name);
        largeContext();
        for(String[] pair:PAIRS){
            String a=pair[0],b=pair[1];
            if(!slotReaders.containsKey(a)||!slotReaders.containsKey(b))continue;
            println("GAMEINFO via_"+a+"_"+b+"="+common(slotReaders.get(a),slotReaders.get(b))+","+
                common(handleReaders.get(a),handleReaders.get(b))+","+common(handleReaders.get(a),topics.get(b).direct)+","+common(handleReaders.get(b),topics.get(a).direct));
        }
    }

    private void mechanicsReport() throws Exception {
        for(String name:FOCUS)siteContext(name,topics.get(name));
        for(String[] pair:PAIRS)pair(pair[0],pair[1]);
        indirectReport();
        flows();
        for(var e:params.entrySet()){
            StringJoiner values=new StringJoiner(",");
            for(long value:e.getValue())values.add(Long.toString(value));
            println("GAMEINFO setting_"+e.getKey()+"="+values);
        }
        println("GAMEINFO formula="+formulas.size());
    }

    private static class Topic {
        final Pattern names;
        int labels, imports, refs, extra;
        Set<Address> observed = new HashSet<>();
        Set<Address> code = new HashSet<>();
        Set<Function> direct = new HashSet<>();
        Set<Function> callers = new HashSet<>();
        Topic(String expr) {names=Pattern.compile(expr, Pattern.CASE_INSENSITIVE);}
    }
    private final Map<String,Topic> topics = new LinkedHashMap<>();
    private void group(Address addr,String value,boolean external, boolean extra) throws Exception {
        if (value.length()>512) return;
        if(mechanics && !external) parameter(addr,value.replace("_","").replace(" ",""));
        String label=value.replace("_","").replace(" ","").replace("-","");
        for (Topic t:topics.values()) {
            if (!t.names.matcher(label).find()) continue;
            if(!t.observed.add(addr)) continue;
            if(external) t.imports++;
            else {t.labels++; if(extra) t.extra++;}
            collect(t,addr,external);
        }
    }
    // Include calls through the import address table. Count a code site only once per topic.
    private void collect(Topic t, Address addr, boolean followImport) throws Exception {
        var refs=currentProgram.getReferenceManager().getReferencesTo(addr);
        while(refs.hasNext()){
            var src=refs.next().getFromAddress();
            var f=currentProgram.getFunctionManager().getFunctionContaining(src);
            if(f!=null && !f.isExternal() && currentProgram.getListing().getInstructionAt(src)!=null){
                t.direct.add(f);
                if(t.code.add(src)) t.refs++;
            }else if(followImport && currentProgram.getMemory().contains(src)
                     && currentProgram.getListing().getInstructionContaining(src)==null){
                collect(t,src,false);
            }
        }
    }
    // Look for additional short, terminated labels in initialized data only. No output of text.
    // The fast auto-analysis may time out before defining string data.
    private long scanData() throws Exception {
        long total=0;
        for(MemoryBlock b:currentProgram.getMemory().getBlocks()){
            if(!b.isInitialized() || b.isExecute() || !Set.of(".data",".rdata").contains(b.getName()))continue;
            int n=(int)Math.min(b.getSize(), 16L*1024*1024-total);
            if(n==0) break;
            byte[] bytes=new byte[n];
            n=b.getBytes(b.getStart(),bytes);
            total+=n;
            for(int width=1;width<=2;width++) {
                for(int start=0;start+width<=n;){
                    monitor.checkCancelled();
                    int i=start;
                    while(i+width<=n && bytes[i]>=32 && bytes[i]<=126 && (width==1 || bytes[i+1]==0)) i+=width;
                    int count=(i-start)/width;
                    if(count>=5 && count<=512 && i+width<=n && bytes[i]==0 && (width==1 || bytes[i+1]==0)){
                        String value=new String(bytes,start,i-start,width==1 ?
                            java.nio.charset.StandardCharsets.US_ASCII : java.nio.charset.StandardCharsets.UTF_16LE);
                        group(b.getStart().add(start),value,false,true);
                    }
                    start=i+width;
                }
            }
        }
        return total;
    }
    private void scanTopics(boolean details) throws Exception {
        for(String[] row:TOPICS) topics.put(row[0],new Topic(row[1]));
        mechanics=details;
        if(mechanics) for(String[] row:DETAILS) topics.put(row[0],new Topic(row[1]));
        var p=currentProgram;
        var data=p.getListing().getDefinedData(true);
        int strings=0;
        while(data.hasNext()){
            monitor.checkCancelled();
            var d=data.next();
            if(d.getLength()<=1026 && d.hasStringValue() && d.getValue() instanceof String s){
                strings++;
                group(d.getAddress(),s,false,false);
            }
        }
        var symbols=p.getSymbolTable().getExternalSymbols();
        while(symbols.hasNext()){
            var sym=symbols.next();
            group(sym.getAddress(),sym.getName(),true,false);
        }
        println("GAMEINFO scanned="+scanData());
        println("GAMEINFO analysis="+(analysisTimeoutOccurred()?"partial":"completed"));
        println("GAMEINFO functions="+p.getFunctionManager().getFunctionCount());
        println("GAMEINFO labels="+strings);
    }
    private void profile() throws Exception {
        scanTopics(Arrays.asList(getScriptArgs()).contains("mechanics"));
        if(mechanics) {
            mechanicsReport();
            for(String[] row:DETAILS) topics.remove(row[0]);
        }
        for(var e:topics.entrySet()){
            var t=e.getValue();
            for(Function f:t.direct){
                monitor.checkCancelled();
                for(Function caller:f.getCallingFunctions(monitor)) if(!caller.isExternal()) t.callers.add(caller);
            }
            println("GAMEINFO extra_"+e.getKey()+"="+t.extra);
            println("GAMEINFO topic_"+e.getKey()+"="+t.labels+","+t.imports+","+t.refs+","+t.direct.size()+","+t.callers.size());
        }
        for(var a:topics.entrySet()) for(var b:topics.entrySet()){
            if (a.getKey().equals(b.getKey())) continue;
            // Source functions in A that call at least one B function, not total calls.
            int links=0;
            for(var f:a.getValue().direct) if(b.getValue().callers.contains(f)) links++;
            if(links>0)println("GAMEINFO link_"+a.getKey()+"_"+b.getKey()+"="+links);
        }
    }
    // Only a fixed vocabulary and inventory ordinals may leave this pass.
    private static String service(String name) {
        return switch (name) {
            case "QueryPerformanceCounter", "QueryPerformanceFrequency", "GetTickCount", "GetTickCount64", "timeGetTime" -> "timer";
            case "CreateFileW", "CreateFileA", "OpenFile" -> "file_open";
            case "ReadFile", "ReadFileEx", "fread" -> "file_read";
            case "WriteFile", "WriteFileEx", "fwrite" -> "file_write";
            case "HeapAlloc", "VirtualAlloc", "malloc", "calloc", "realloc" -> "allocate";
            case "VirtualFree", "HeapFree", "free" -> "release";
            case "memcpy", "memmove", "RtlMoveMemory" -> "copy";
            case "memset", "RtlZeroMemory" -> "fill";
            case "memcmp", "strcmp", "wcscmp", "CompareStringW" -> "compare";
            case "CreateThread", "CreateThreadpoolWork", "QueueUserWorkItem" -> "start_work";
            case "Sleep", "SleepEx", "WaitForSingleObject", "WaitForMultipleObjects", "WaitForSingleObjectEx" -> "wait";
            case "EnterCriticalSection", "AcquireSRWLockExclusive", "AcquireSRWLockShared" -> "lock";
            case "LeaveCriticalSection", "ReleaseSRWLockExclusive", "ReleaseSRWLockShared" -> "unlock";
            case "XInputGetState", "GetKeyState", "GetAsyncKeyState", "GetRawInputData" -> "input_read";
            case "XInputSetState" -> "vibration";
            case "D3D12CreateDevice", "D3D11CreateDevice", "CreateDXGIFactory", "CreateDXGIFactory2" -> "graphics_init";
            case "XAudio2Create" -> "audio_init";
            case "CreateWindowExW", "CreateWindowExA" -> "window_create";
            case "MultiByteToWideChar", "WideCharToMultiByte" -> "convert_text";
            default -> "";
        };
    }

    private static class Hint {
        String action = "";
        final Set<String> tags = new TreeSet<>();
        final Set<Integer> imports = new TreeSet<>(), jumps = new TreeSet<>();
        int thunk;
        static String join(Set<Integer> values) {
            var s = new StringJoiner(" ");
            for (int n : values) s.add(Integer.toString(n));
            return s.toString();
        }
    }

    // Keep the address-table references separate from resolved direct calls.
    private void incoming(Map<Function,Hint> hints, Address to, int id, boolean external, boolean indirect) throws Exception {
        var refs = currentProgram.getReferenceManager().getReferencesTo(to);
        while (refs.hasNext()) {
            monitor.checkCancelled();
            var ref = refs.next();
            var from = ref.getFromAddress();
            var f = currentProgram.getFunctionManager().getFunctionContaining(from);
            var ins = currentProgram.getListing().getInstructionAt(from);
            if (ins != null && hints.containsKey(f)) {
                if (external) hints.get(f).imports.add(id);
                else if (!from.equals(to) && !f.getEntryPoint().equals(to) && ref.getReferenceType().isJump())
                    hints.get(f).jumps.add(id);
            } else if (external && !indirect && f == null && currentProgram.getMemory().contains(from)) {
                incoming(hints, from, id, true, true);
            }
        }
    }

    // Narrow x86 idioms. Do not infer a source type or whether a return register is consumed.
    private String idiom(Function f) {
        if (f.isExternal()) return service(f.getName());
        if (f.isThunk() || f.getBody().getNumAddresses()>24 || f.getBody().getNumAddressRanges()!=1 ||
            !currentProgram.getLanguage().getProcessor().toString().equalsIgnoreCase("x86")) return "";
        var it=currentProgram.getListing().getInstructions(f.getBody(),true);
        if (!it.hasNext()) return "";
        var op=it.next();
        if (!op.getMinAddress().equals(f.getEntryPoint())) return "";
        if (!it.hasNext()) return op.getMnemonicString().equals("RET") ? "return_only" : "";
        var ret=it.next();
        if (it.hasNext() || !ret.getMnemonicString().equals("RET") || !ret.getMinAddress().equals(op.getFallThrough())
            || op.getNumOperands()!=2 || op.getLength()+ret.getLength()!=f.getBody().getNumAddresses()) return "";
        var dst=op.getRegister(0);
        var src=op.getRegister(1);
        var name=op.getMnemonicString();
        if (dst!=null && Set.of("EAX","RAX").contains(dst.getName())) {
            if (name.equals("XOR") && dst.equals(src)) return "zero_result";
            if (name.equals("LEA")) return "address_math";
            if (name.equals("MOV") && ghidra.program.model.lang.OperandType.isScalar(op.getOperandType(1))) return "constant_result";
            if (name.equals("MOV") && src!=null) return "register_copy";
        }
        if (name.startsWith("MOV")) {
            if (ghidra.program.model.lang.OperandType.isIndirect(op.getOperandType(1)) && dst!=null) return "short_load";
            if (ghidra.program.model.lang.OperandType.isIndirect(op.getOperandType(0)) && src!=null) return "short_store";
        }
        return "";
    }

    private void hints(String path) throws Exception {
        topics.put("stealth",new Topic("stealth|assassinat|silentkill|sneakattack"));
        topics.put("crouch",new Topic("crouch|lowstance"));
        topics.put("npc",new Topic("npcstate|nonplayer|behavior(tree|node)|behaviour(tree|node)|aiperception|patrolroute|navmesh|pathfind"));
        scanTopics(true);
        var fm = currentProgram.getFunctionManager();
        var entries = new ArrayList<Function>();
        fm.getFunctions(true).forEachRemaining(entries::add);
        fm.getExternalFunctions().forEachRemaining(entries::add);
        var ids = new HashMap<Address,Integer>();
        var hints = new HashMap<Function,Hint>();
        for (Function f:entries) {
            ids.put(f.getEntryPoint(), ids.size()+1);
            hints.put(f, new Hint());
        }
        for (var topic:topics.entrySet()) {
            for (Function f:topic.getValue().direct) hints.get(f).tags.add(topic.getKey());
        }
        for (Function f:entries) {
            monitor.checkCancelled();
            Hint h=hints.get(f);
            h.action=idiom(f);
            var target=f.getThunkedFunction(false);
            if (target!=null) h.thunk=ids.getOrDefault(target.getEntryPoint(),0);
            incoming(hints,f.getEntryPoint(),ids.get(f.getEntryPoint()),f.isExternal(),false);
        }
        try (var out=java.nio.file.Files.newBufferedWriter(java.nio.file.Path.of(path), java.nio.file.StandardOpenOption.CREATE_NEW)) {
            for (Function f:entries) {
                var h=hints.get(f);
                out.write(ids.get(f.getEntryPoint())+","+f.getID()+","+h.action+","+String.join(" ",h.tags)+","+h.thunk+
                    ","+Hint.join(h.imports)+","+Hint.join(h.jumps)+"\n");
            }
        }
        println("WALK_HINTS="+entries.size());
    }

    @Override public void run() throws Exception {
        String[] args=getScriptArgs();
        if (args.length==2 && args[0].equals("hints")) {
            hints(args[1]);
            return;
        }
        if (Arrays.asList(getScriptArgs()).contains("configure")) {
            // Keep the game inventory bounded. The global constant-propagation pass can
            // exhaust the JVM before the per-file deadline is observed on large inputs.
            for (String key : getCurrentAnalysisOptionsAndValues(currentProgram).keySet()) {
                // Stack recovery over huge registration functions can exhaust the heap
                // before the timeout. The concept pass decompiles its own bounded sample.
                if (key.endsWith("Constant Reference Analyzer") || (key.equals("Stack") && Arrays.asList(getScriptArgs()).contains("probe"))) {
                    setAnalysisOption(currentProgram,key,"false");
                }
            }
            return;
        }
        var p = currentProgram;
        println("GAMEINFO format=" + p.getExecutableFormat());
        println("GAMEINFO abi=" + p.getLanguageID() + " " + p.getCompilerSpec().getCompilerSpecID());
        TreeMap<String,Long> groups = new TreeMap<>();
        for (MemoryBlock b: p.getMemory().getBlocks()) {
            String name = b.getName().toLowerCase(Locale.ROOT);
            String label = switch(name){
                case ".rsrc" -> "resources";
                case ".pdata", ".xdata" -> "runtime_metadata";
                case ".text" -> "code";
                case ".rdata" -> "constant_data";
                case ".data", ".bss" -> "working_data";
                default -> "other";
            };
            groups.merge(label,b.getSize(),Long::sum);
        }
        for(var e:groups.entrySet())println("GAMEINFO bytes_"+e.getKey()+"="+e.getValue());
        TreeSet<String> components=new TreeSet<>();
        var libs=p.getExternalManager().getExternalLibraryNames();
        for(String lib: libs) {
            var key=lib.toLowerCase(Locale.ROOT);
            if (key.matches("(d3d[0-9]+|dxgi|d3dcompiler_[0-9]+|vulkan-1|opengl32|directml|xinput[0-9_]+|dinput8|xaudio[0-9_]+|dsound|winmm|fmod[a-z0-9]*|bink[0-9a-z]*|fidelityfx_[a-z0-9_]+|nvngx_dlss[a-z_]*|libxess|x3daudio[0-9_]+|mfplat|dxcompiler|dwrite|gameinput|xinputuap|sdl[23]|amd_ags_x64|oo2core_[0-9]+_win64)\\.dll")) components.add(key);
        }
        println("GAMEINFO library_count="+libs.length);
        println("GAMEINFO media="+String.join(",",components));
        if(Arrays.asList(getScriptArgs()).contains("systems"))profile();
        println("GAMEINFO done=true");
    }
}
