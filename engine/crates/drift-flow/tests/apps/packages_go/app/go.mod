module example.com/app

go 1.22

require (
	fake.example/Upper v1.0.0
	fake.example/absent v0.1.0
	fake.example/dual v1.1.0
	fake.example/fakehttp v1.2.0
	fake.example/local v0.0.0
	fake.example/native v0.3.0 // indirect
	fake.example/wrap v0.5.0
)

replace fake.example/local => ../local
