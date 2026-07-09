#![no_std] //不链接rust标准库
#![no_main] //禁用所有rust层级的入口点
#![reexport_test_harness_main = "test_main"]
#![feature(custom_test_frameworks)]
#![test_runner(crate::test_runner)]

mod vga_buffer;
use core::panic::PanicInfo;
mod serial;

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    println!("{}", _info);
    loop {}
}

#[cfg(test)]
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    serial_println!("[failed]\n");
    serial_println!("[Error: {}\n", info);
    exit_qemu(QemuExitCode::Failed);
    loop {}
}
//使用no_mangle来实现禁用名称重整,来保证编译器输出一个_start的函数
//使用"C"来保证编译器使用c语言的调用约定
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    println!("helloooo");
    #[cfg(test)]
    test_main();
    loop {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum QemuExitCode {
    Success = 0x10,
    Failed = 0x11,
}
pub fn exit_qemu(exit_code: QemuExitCode) {
    use x86_64::instructions::port::Port;
    unsafe {
        let mut port = Port::new(0xf4);
        port.write(exit_code as u32);
    }
}
#[cfg(test)] //使用cfg(test)属性来保证该函数只会出现在测试中
pub fn test_runner(tests: &[&dyn Fn()]) {
    serial_println!("Running {} tests", tests.len());
    for test in tests {
        test.run();
    }
    exit_qemu(QemuExitCode::Success);
}
#[test_case]
fn trivial_assertion() {
    assert_eq!(0, 1);
}
pub trait Testable {
    fn run(&self) -> ();
}
impl<T> Testable for T
where
    T: Fn(),
{
    fn run(&self) {
        serial_print!("{}...\t", core::any::type_name::<T>());
        self();
        serial_println!("[Ok]");
    }
}
